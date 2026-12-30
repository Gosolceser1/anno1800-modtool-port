//! Item editor (`ITEM_EDITOR`, 72712-73500).
//!
//! As in the original the controls hold the item: loading writes them, saving
//! reads them (see `item_form.rs` and `item_lists.rs`). Only what no control
//! holds is kept in [`Item`].

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::Document;
use modtool_features::editors::{get_max_res_for_population, refresh_tab_residents};
use modtool_features::editors_objects::{
    ITEM_ANCHOR_GUID, ItemEditor, ItemModel, ItemSaveOptions, KnownOrigins, OriginRow, autoit_int,
    item_handle_calc, read_reward_pool_items,
};
use modtool_features::export::{
    ExportRequest, ModToolData, add_file_documents, product_icon_filename,
};
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SendMessageW};

use crate::app::{
    APP_TITLE, EditorKind, LaunchOptions, PickerSeam, apply_about_outcome,
    apply_export_modtool_block, base_modtool_data, modtool_author, open_external_xml_editor,
    parse_import_guid, pick_import_object_seam, pick_object_percent, pick_object_replace,
    pick_quick, restore_quick, save_form_quick_compat,
};
use crate::dialogs::{YesNoOptions, YesNoResult, yes_no};
use crate::editor_tools::*;
use crate::finder_ui::FinderCatalog;
use crate::form::Lang;
use crate::form::{Kind, translate};
use crate::form_data_item::{ITEM_CONTROLS, ITEM_MENUS, ITEM_WINDOW};
use crate::history_side::HistoryHost;
use crate::infomsg_ui::COL_BACK;
use crate::item_booster::{KINDS, Offer, Residents};
use crate::item_form::{self, OBJECT_BUTTONS, RARITIES, RESIDENT_CHECKBOXES};
use crate::item_lists;
use crate::itempreview_ui::{ItemPreview, ItemPreviewOptions};
use crate::load_helpers::{UsageList, show_guid, usage_lists};
use crate::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::product::{GuidAllocator, TriggerState, free_guid_with_extra};
use crate::product_demand::{NEED_POPULATION_GUIDS, needs_for_index};
use crate::quickload::QuickRequest;
use crate::resources::Resources;
use crate::save_tools::{self, ExportTriggers, SavedMod};
use crate::texts::GameTexts;
use crate::trigger_output::AssetPoolScope;
use crate::vehicle::{is_mod_guid, modops_wrapper_after};

/// Item of the first start: the Writing Machine.
pub const DEFAULT_ITEM_GUID: &str = "110936";

/// `$FLTALLTRADERS` (39321)
const TRADERS: [&str; 3] = [
    "_sGameplayEnd game",
    "_sGameplayMid game",
    "_sGameplayEarly game",
];
/// Buttons that show the goods of the kinds of residents (73236-73271).
const RESIDENT_LABELS: [&str; KINDS] = [
    "$LBLFARMER",
    "$LBLWORKER",
    "$LBLARTISAN",
    "$LBLENGINEER",
    "$LBLINVESTOR",
    "$LBLSCHOLAR",
    "$LBLJOURNALERO",
    "$LBLOBRERO",
    "$LBLEXPLORER",
    "$LBLTECHNICIAN",
    "$LBLSHEPHERD",
    "$LBLELDER",
];
/// Page of the residents on `$TAB1`.
const RESIDENTS_PAGE: usize = 2;
const PRODUCTS: &str = "#_pProducts";
/// Kind of list whose entries have a probability.
const WEIGHTED_POOL: &str = "RewardItemPool";
/// Replaced goods that `$BTREMOVEMODE` sets (72940).
const REMOVE_MODE_GOODS: [&str; 2] = ["1591", "1955"];
const NM_DBLCLK: i32 = -3;
const TTM_POP: u32 = 0x041C;

thread_local! {
    /// `$G_ITEM_LINK_RANGE` (39606)
    static LINKED_RANGE: Cell<bool> = const { Cell::new(true) };
    /// `$G_ACTIVEITEMTAB`
    static ACTIVE_PAGE: Cell<usize> = const { Cell::new(0) };
}

/// What no control holds.
struct Item {
    /// The asset that saving starts from.
    asset_xml: String,
    /// `$G_LF_ITEM`
    source_guid: String,
    /// The item as loaded.
    editor: ItemEditor,
    /// Lists of the game that already contain the item.
    known: KnownOrigins,
    loaded_name: String,
    /// Description as loaded; a changed one gets its own text GUID.
    loaded_description: String,
    /// Text GUIDs that belong to this item only.
    own_texts: Vec<String>,
}

struct ExportBundle {
    model: ItemModel,
    name: String,
    description_guid: String,
    description: String,
    output: String,
    modtool: ModToolData,
    author: String,
    collector: String,
    /// Own effect lists that go into the mod, with their names.
    list_names: Vec<(String, String)>,
    notes: Vec<String>,
}

pub struct ItemApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<LoadedCatalog>,
    texts: GameTexts,
    item: Option<Item>,
    trigger: TriggerState,
    /// `$RESFIELD` of the target list.
    residents: Residents,
    /// `$ISUPPLYAMOUNT` when it got the focus.
    supply_before: String,
    /// List and row under the mouse.
    hovered: Option<(&'static str, usize)>,
    current_icon: Option<String>,
    preview: Option<ItemPreview>,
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

impl HistoryHost for ItemApp {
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

impl ItemApp {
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
        let mut window = ITEM_WINDOW;
        window.title = APP_TITLE;
        let form = NativeForm::create(
            &window,
            ITEM_CONTROLS,
            ITEM_MENUS,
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
            item: None,
            trigger: TriggerState {
                bind: crate::trigger_panel::bound(),
                ..TriggerState::default()
            },
            residents: Residents::default(),
            supply_before: String::new(),
            hovered: None,
            current_icon: None,
            preview: None,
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

    /// 72720-72753 and the resident labels (62582)
    fn initialise_controls(&mut self) {
        let lang = self.lang;
        item_form::fill_choices(&self.form, lang);
        self.form.set_text("$LBAPPTITLE", "");
        self.form.set_text("$IPRICE", "100000");
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.show_link();
        let tip = translate(
            lang,
            "Manual settings are NOT recommended!\\nUse [Choose boosters] instead.",
        )
        .replace("\\n", "\n");
        for var in ["$BTADDRESBONUS", "$BTDELETERESBONUS", "$BTCLEARRESBONUS"] {
            self.form.update_tip(var, &tip);
        }
        let folder = self.population_folder();
        for (kind, label) in RESIDENT_LABELS.into_iter().enumerate() {
            let tip = format!(
                "{} {} max.\r\n{}",
                get_max_res_for_population(&folder, kind),
                translate(lang, "Residents"),
                translate(lang, "Click for information")
            );
            self.form.update_tip(label, &tip);
        }
        self.form.select_tab("$TAB1", ACTIVE_PAGE.get());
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
            self.show_list_tip();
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
        self.close_preview();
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
            .or_else(|| save_tools::last_object(&self.resources, EditorKind::Item))
            .unwrap_or_else(|| DEFAULT_ITEM_GUID.to_owned());
        let record = loaded
            .find_object(&requested)
            .or_else(|| loaded.find_object(DEFAULT_ITEM_GUID));
        if let Some(record) = record
            && self.load_record(record)
        {
            self.load_quick_state();
        }
    }

    fn guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn text_for(&self, guid: &str) -> String {
        item_form::text_for(&self.texts, guid)
    }

    /// `MODGETTEMPLATE`
    fn template_of(&self, guid: &str) -> String {
        let Some(loaded) = self.loaded.as_ref() else {
            return String::new();
        };
        loaded
            .find_object(guid.trim())
            .map(|record| loaded.catalog.assets[record].template.clone())
            .unwrap_or_default()
    }

    // Loading ----------------------------------------------------------------

    /// `LOADITEMXML` (49395)
    fn load_record(&mut self, record: usize) -> bool {
        let _wait = WaitCursor::new();
        let Some(loaded) = self.loaded.as_mut() else {
            return false;
        };
        loaded.restore_record(record);
        let guid = loaded.catalog.assets[record].guid.clone();
        let read = || -> Result<(String, ItemEditor), String> {
            let (document, node) = asset_copy(loaded, &guid)?;
            let xml = serialize_asset_xml(&document, node).map_err(|error| error.to_string())?;
            let mut editor =
                ItemEditor::load_node(&document, node).map_err(|error| error.to_string())?;
            // 49732: the goods are in a pool of their own.
            let pool = editor.model.passive_trade.as_ref();
            if let Some(pool) = pool.and_then(|passive| passive.gen_pool.clone())
                && let Ok((document, node)) = asset_copy(loaded, &pool)
            {
                editor.attach_passive_pool_items(read_reward_pool_items(&document, node));
            }
            Ok((xml, editor))
        };
        match read() {
            Ok((asset_xml, editor)) => {
                self.show_item(asset_xml, editor);
                true
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, "ERROR", 0x30);
                false
            }
        }
    }

    /// The lists of the game with this item: origins and the crafters of Cape
    /// Trelawney and the Arctic.
    fn usage(&self, guid: &str) -> (Vec<OriginRow>, bool, bool) {
        let (Some(loaded), Some(files)) =
            (self.loaded.as_ref(), self.resources.editor_files.as_deref())
        else {
            return Default::default();
        };
        let find = |folder: &str, tag: &str, parent: Option<&str>| -> Vec<UsageList> {
            usage_lists(loaded, files, &self.texts, guid, folder, tag, parent)
        };
        let crafters = find("_lNate", "Item", Some("CraftableItems"));
        let crafted_by = |list: &str| crafters.iter().any(|entry| entry.guid == list);
        let origins = find("_lAllSources", "ItemLink", None)
            .into_iter()
            .map(|list| OriginRow {
                name: Some(list.name),
                weight: self.origin_weight(&list.guid, list.weight.as_deref()),
                list_type: list.guid,
            })
            .collect();
        (origins, crafted_by("77"), crafted_by("117422"))
    }

    /// The probability of an item in a list: 50 when none is given (49357).
    fn origin_weight(&self, list: &str, weight: Option<&str>) -> Option<String> {
        let given = weight.map(str::trim).filter(|weight| !weight.is_empty());
        given
            .or_else(|| (self.template_of(list) == WEIGHTED_POOL).then_some("50"))
            .map(str::to_owned)
    }

    /// `LOADITEMXML_INTERNAL` (49437) and the steps after it.
    fn show_item(&mut self, asset_xml: String, mut editor: ItemEditor) {
        let guid = editor.model.guid.clone();
        let editor_files = self.resources.editor_files.clone();
        save_tools::keep_working_copy(&self.resources, &guid);
        let (origins, trelawney, arctic) = self.usage(&guid);
        editor.model.origins = origins;
        editor.model.nate_trelawney = trelawney;
        editor.model.nate_arctic = arctic;
        editor.model.craftable_flag = None;
        editor.baseline = editor.model.clone();
        let known = match is_mod_guid(&guid) {
            true => KnownOrigins::default(),
            false => KnownOrigins {
                rows: editor.model.origins.clone(),
                trelawney,
                arctic,
            },
        };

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
                AssetPoolScope::Items,
                false,
            )
        {
            self.trigger = trigger;
        }
        // LOADMODTOOLDATA (48852)
        if let Some(block) = save_tools::load_modtool_block(editor_files.as_deref(), &guid) {
            save_tools::show_modtool_block(&self.form, self.lang, &block);
            if let Some(state) = &block.data.trigger_state {
                self.trigger = trigger_state_from_output(state, &self.texts);
                self.trigger.bind = crate::trigger_panel::bound();
            }
            let mut goods = block.data.item_harbour_activity.clone();
            goods.sort();
            goods.dedup();
            if !goods.is_empty() {
                item_lists::set_passive_goods(&mut editor.model, &goods);
            }
            if !block.data.item_origins.is_empty() {
                let mut origins: Vec<OriginRow> = Vec::new();
                for (list, weight) in &block.data.item_origins {
                    if !origins.iter().any(|row| row.list_type == *list) {
                        origins.push(OriginRow {
                            name: None,
                            list_type: list.clone(),
                            weight: self.origin_weight(list, Some(weight)),
                        });
                    }
                }
                editor.model.origins = origins;
            }
            if let Some((trelawney, arctic)) = block.data.item_craftable {
                editor.model.nate_trelawney = trelawney;
                editor.model.nate_arctic = arctic;
            }
        }

        let name = match self.text_for(&guid) {
            name if name == guid => editor.model.standard.name.clone().unwrap_or(name),
            name => name,
        };
        let mut own_texts = Vec::new();
        let description_guid = match editor.model.standard.info_description.clone() {
            Some(description) if !description.trim().is_empty() => description,
            _ => {
                let new = self.free_guid(&[&guid]);
                self.texts.insert(&new, "");
                own_texts.push(new.clone());
                new
            }
        };
        self.close_preview();
        self.current_icon = None;
        self.residents = Residents::default();
        item_form::show(
            &self.form,
            &editor.model,
            &self.texts,
            &self.resources,
            editor_files.as_deref(),
        );
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description_guid);
        self.form.set_text("$INAME", &name);
        let description = self.text_for(&description_guid);
        self.form.set_text("$IDESC", &description);
        self.item = Some(Item {
            asset_xml,
            source_guid: guid.clone(),
            editor,
            known,
            loaded_name: self.form.text("$INAME"),
            loaded_description: self.form.text("$IDESC"),
            own_texts,
        });
        self.draw_icon();
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        self.form.set_text("$LBAPPTITLE", "");
        self.bound_once = true;
        if crate::paths::uses_home() {
            let home = crate::paths::home(&self.resources);
            save_tools::remember_last_object(&home, EditorKind::Item, &guid);
        }
        if self.residents_shown() {
            self.refresh_residents();
        }
        // LOADGENERAL (52075)
        self.form.set_focus_var("$DEFIMPORT");
        // The changes of the fields above are not the user's.
        let _ = drain_events();
        self.add_to_history(&guid);
    }

    /// The item as the controls show it.
    fn read_form(&self) -> Option<ItemModel> {
        let item = self.item.as_ref()?;
        let mut model = item_form::read(&self.form, &item.editor.model);
        model.guid = self.guid();
        let name = self.form.text("$INAME");
        if name != item.loaded_name {
            model.standard.name = Some(name);
        }
        let description = self.form.text("$IGUID_D");
        model.standard.info_description = Some(description.trim().to_owned());
        Some(model)
    }

    /// `UPDATEICON`: the background goes with the rarity.
    fn draw_icon(&self) {
        let rarity = self.form.combo_selected("$CBRARITY").unwrap_or(0);
        let rarity = RARITIES.get(rarity).unwrap_or(&"Common");
        let mut backdrop = format!("back_{}.bmp", rarity.to_lowercase());
        if self.resources.res_file(&backdrop).is_none() {
            backdrop = "back_factory.bmp".to_owned();
        }
        let icon = self.current_icon_path().unwrap_or_default();
        self.icons().update_icon(&self.form, &icon, &backdrop);
    }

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

    // Residents and boosters ---------------------------------------------------

    fn population_folder(&self) -> PathBuf {
        let layout = demand_layout(&self.resources);
        if let Err(error) = crate::demand_ui::ensure_population_copy(&layout) {
            eprintln!("warning: {error}");
        }
        layout.population_temp_dir()
    }

    fn residents_shown(&self) -> bool {
        self.form.tab_selected("$TAB1") == Some(RESIDENTS_PAGE)
    }

    /// `$TABREFRESH = 1` (73059-73108): which residents the targets contain.
    fn refresh_residents(&mut self) {
        let form = &self.form;
        let targets: Vec<String> = (0..form.listview_count("$LTARGETLIST"))
            .map(|row| form.listview_cell("$LTARGETLIST", row, 1))
            .collect();
        let files = self.resources.editor_files.as_deref();
        let targets = crate::effectlist_ui::trace_guid_rows(&targets, files);
        let folder = self.population_folder();
        let residents = Residents::of(&targets, |kind| get_max_res_for_population(&folder, kind));
        for (kind, label) in RESIDENT_LABELS.into_iter().enumerate() {
            let found = residents.0[kind].is_some();
            form.set_enabled_var(label, found);
            form.set_checked(RESIDENT_CHECKBOXES[kind], found);
        }
        form.set_text("$IBASE", &residents.base().to_string());
        let color = if residents.valid() {
            10_547_360
        } else {
            15_769_760
        };
        form.set_bk_color_var("$BTBOOSTER", Some(color));
        self.residents = residents;
    }

    /// `ITEMHANDLECALC` (66764). Without a supply or known residents the
    /// original writes 0 and so loses the value; it stays as it is here.
    fn calculate(&mut self) {
        self.refresh_residents();
        let supply = self.form.text("$ISUPPLYAMOUNT");
        if autoit_int(&supply) > 0 && self.residents.count() > 0 {
            let base = self.form.text("$IBASE");
            let goods = self.form.listview_count("$LRESIDENTBONUS");
            let result = item_handle_calc(self.residents.count(), &supply, &base, goods);
            self.form.set_text("$IRESIDENTSMAX", &result);
        }
    }

    /// `REFRESHTABRESIDENTS` (53034)
    fn show_booster_result(&self) {
        let result = refresh_tab_residents(
            self.form.listview_count("$LRESIDENTBONUS") as i64,
            &self.form.text("$ISUPPLYAMOUNT"),
            &self.form.text("$IBASE"),
        );
        if let Some(result) = result {
            self.form.set_text("$IRESIDENTSMAX", &result.to_string());
        }
    }

    fn yes_no(&self, text: &str, mode: i32) -> YesNoResult {
        let options = YesNoOptions {
            text: &translate(self.lang, text),
            mode,
            ..Default::default()
        };
        yes_no(self.form.hwnd, self.lang, &self.resources, &options)
    }

    /// `GETBOTHNEEDS`
    fn needs(&self, kind: usize) -> Vec<String> {
        needs_for_index(&demand_layout(&self.resources), kind)
            .map(|needs| needs.both())
            .unwrap_or_default()
    }

    /// `$BTBOOSTER` (73110-73235)
    fn choose_boosters(&mut self) {
        self.calculate();
        if !self.residents.valid() {
            self.yes_no("You have chosen an invalid combination of residents", 2);
            return;
        }
        let choose = match self.yes_no("Choose different bonus goods?", 0) {
            YesNoResult::Yes => true,
            YesNoResult::No => false,
            YesNoResult::Cancel => return,
        };
        self.form.listview_clear("$LRESIDENTBONUS");
        let single = self.residents.count() == 1;
        let mut offer = Offer::default();
        for kind in 0..KINDS {
            if self.residents.0[kind].is_none() {
                continue;
            }
            let (goods, missing) = offer.next(&self.needs(kind), self.residents.goods(kind));
            if missing == 0 {
                continue;
            }
            let chosen = if choose {
                match self.ask_goods(kind, &goods, (!single).then_some(missing)) {
                    Some(chosen) => chosen,
                    None => break,
                }
            } else {
                goods.into_iter().take(missing).collect()
            };
            for good in chosen {
                if self.add_bonus_good(&good) {
                    offer.choose(&good);
                }
            }
            self.show_booster_result();
        }
    }

    /// Goods for one kind of residents; `count` = `None` allows any number.
    fn ask_goods(
        &self,
        kind: usize,
        goods: &[String],
        count: Option<usize>,
    ) -> Option<Vec<String>> {
        let number = count.map_or(String::new(), |count| format!("{count} "));
        let subtitle = format!(
            "{} {number}{}",
            translate(self.lang, "Choose"),
            translate(self.lang, "object(s)")
        );
        self.tools()
            .choose(&Choice {
                title: &self.text_for(NEED_POPULATION_GUIDS[kind]),
                subtitle: &subtitle,
                entries: goods,
                numsel: count.map_or(1000, |count| count as i32),
                checkboxes: 1,
                width: 400,
                height: 300,
                sort: true,
                regions: false,
            })
            .filter(|chosen| !chosen.is_empty())
    }

    /// A row in `$LRESIDENTBONUS`; goods with the same name count as one.
    fn add_bonus_good(&self, guid: &str) -> bool {
        let list = "$LRESIDENTBONUS";
        let name = self.text_for(guid);
        let known = (0..self.form.listview_count(list))
            .any(|row| self.form.listview_cell(list, row, 0) == name);
        if !known {
            self.add_row(list, &[&name, " ", guid]);
        }
        !known
    }

    /// The labels of the residents: what they need.
    fn show_needs(&mut self, kind: usize) {
        let needs = self.needs(kind);
        self.tools().choose(&Choice {
            title: &self.text_for(NEED_POPULATION_GUIDS[kind]),
            subtitle: &translate(self.lang, "Basic demand"),
            entries: &needs,
            numsel: -1,
            checkboxes: 1,
            width: 400,
            height: 300,
            sort: true,
            regions: false,
        });
    }

    // Lists --------------------------------------------------------------------

    fn add_row(&self, list: &str, cells: &[&str]) {
        let cells: Vec<String> = cells.iter().map(|cell| (*cell).to_owned()).collect();
        self.form.listview_add_row(list, &cells);
    }

    /// `SCOLONSTRINGTOLISTVIEW` / `PASSIVETRADESTRINGTOLISTVIEW` (49348) for
    /// `GUID` or `name->GUID` entries.
    fn add_objects(&self, list: &str, entries: &[String]) {
        for entry in entries {
            let (name, guid) = match entry.rsplit_once("->") {
                Some((name, guid)) => (name.replace("].xml", ""), guid.trim()),
                None => (self.text_for(entry), entry.trim()),
            };
            let known = (0..self.form.listview_count(list))
                .any(|row| self.form.listview_cell(list, row, 1).trim() == guid);
            if known || guid.is_empty() {
                continue;
            }
            let weight = match list {
                "$LORIGINSLIST" => self.origin_weight(guid, None),
                _ => None,
            };
            match weight {
                Some(weight) => self.add_row(list, &[&name, guid, &weight]),
                None => self.add_row(list, &[&name, guid]),
            }
        }
    }

    /// `QREFRESHLIST` behind the trader and target buttons: adds the objects,
    /// with Shift it replaces the list.
    fn fill_list(&self, list: &str, folders: &[&str], only: &str, replace: bool) {
        if replace || shift_pressed() {
            self.form.listview_clear(list);
        }
        self.tools().add_folders(&self.form, list, folders, only);
    }

    fn selected_cell(&self, list: &str, column: usize) -> String {
        self.form
            .listview_selected(list)
            .map(|row| self.form.listview_cell(list, row, column))
            .unwrap_or_default()
    }

    /// `GETOBJECTPERCENT` with this editor's data.
    fn ask_percent(
        &mut self,
        object: &str,
        percent: &str,
        show_percent: bool,
    ) -> Option<(String, String)> {
        pick_object_percent(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            PRODUCTS,
            object,
            percent,
            show_percent,
        )
        .filter(|(object, _)| !object.trim().is_empty())
    }

    /// `GETOBJECTREPLACE` and its row.
    fn ask_replacement(&mut self, old: &str, new: &str) -> Option<[String; 4]> {
        let (old, new) = pick_object_replace(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            PRODUCTS,
            old,
            new,
        )
        .filter(|(old, _)| !old.trim().is_empty())?;
        Some([self.text_for(&old), self.text_for(&new), old, new])
    }

    /// 72876-72960: change the selected row of a list.
    fn double_click(&mut self, list: &str) {
        let Some(row) = self.form.listview_selected(list) else {
            return;
        };
        let cells: Vec<String> = match list {
            "$LORIGINSLIST" => {
                let guid = self.selected_cell(list, 1);
                if self.template_of(&guid) == WEIGHTED_POOL {
                    let weight = match self.selected_cell(list, 2) {
                        weight if weight.trim().is_empty() => "50".to_owned(),
                        weight => weight,
                    };
                    if let Some(weight) = self.ask("Probability:", &weight, false) {
                        self.form.listview_set_cell(list, row, 2, &weight);
                    }
                }
                return;
            }
            "$LCRAFTITEMS" | "$LGUILDHOUSEACTIONS" | "$LNEEDBONUS" => {
                let (object, amount) = (self.selected_cell(list, 2), self.selected_cell(list, 1));
                let need = list == "$LNEEDBONUS";
                let amount = if need {
                    amount.trim_end_matches('%').trim()
                } else {
                    amount.trim()
                };
                let Some((object, mut amount)) = self.ask_percent(&object, amount, need) else {
                    return;
                };
                if need {
                    amount.push_str(" %");
                } else if list == "$LGUILDHOUSEACTIONS" && !amount.contains('/') {
                    let number = autoit_int(&amount);
                    amount = format!("{number}/{}", number + 3);
                }
                vec![self.text_for(&object), amount, object]
            }
            "$LREPLACE" => {
                let (old, new) = (self.selected_cell(list, 2), self.selected_cell(list, 3));
                match self.ask_replacement(&old, &new) {
                    Some(cells) => cells.to_vec(),
                    None => return,
                }
            }
            _ => return,
        };
        self.form.listview_delete_selected(list);
        self.form.listview_add_row(list, &cells);
    }

    /// 72790-72825: the kind of the list under the mouse.
    fn show_list_tip(&mut self) {
        let front = unsafe { GetForegroundWindow() } == self.form.hwnd;
        let hovered = ["$LORIGINSLIST", "$LTARGETLIST"]
            .into_iter()
            .filter(|_| front)
            .find_map(|list| Some((list, self.form.listview_row_at_mouse(list)?)));
        if hovered == self.hovered {
            return;
        }
        for (list, _) in self.hovered.into_iter().chain(hovered) {
            self.form.update_tip(list, "");
        }
        self.hovered = hovered;
        let Some((list, row)) = hovered else {
            return;
        };
        let mut tip = self.template_of(&self.form.listview_cell(list, row, 1));
        if list == "$LORIGINSLIST" && tip == WEIGHTED_POOL {
            let weight = match self.form.listview_cell(list, row, 2) {
                weight if weight.is_empty() => "50".to_owned(),
                weight => weight,
            };
            tip = format!(
                "{tip}\r\n{} {weight}\r\n{}",
                translate(self.lang, "Probability:"),
                translate(self.lang, "Double click to change")
            );
        }
        self.form.update_tip(list, &tip);
        unsafe { SendMessageW(self.form.tooltip_hwnd(), TTM_POP, 0, 0) };
    }

    /// `$BTRESEARCHORIGINLIST` (73325)
    fn add_research_origin(&mut self) {
        let rarity = self.form.combo_selected("$CBRARITY").unwrap_or(0);
        if rarity == 0 {
            let text = translate(self.lang, "We need at least a level UNCOMMON item.");
            self.tools().info(&text, 0, COL_BACK);
            return;
        }
        let template = self.form.text("$BTTEMPLATE");
        let list = research_list(&template, &self.form.text("$CBITEMTYPE"), RARITIES[rarity]);
        let Some(files) = self.resources.editor_files.as_ref() else {
            return;
        };
        // FileFindFirstFile("?????? [<list>*.xml")
        let guid = fs::read_dir(files.join("_tAll"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| file.file_name().into_string().ok())
            .filter(|name| {
                let name = name.to_lowercase();
                name.split_once(" [").is_some_and(|(guid, rest)| {
                    guid.len() == 6 && rest.starts_with(&list.to_lowercase())
                })
            })
            .min()
            .and_then(|name| Some(name.split_once(" [")?.0.to_owned()));
        if let Some(guid) = guid {
            self.add_objects("$LORIGINSLIST", &[guid]);
        }
    }

    // Events -------------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.history_event(&event) {
            return;
        }
        if let Some(preview) = self.preview.as_mut()
            && (event.window() == preview.hwnd() as isize
                || matches!(event, UiEvent::Key { vk: 0x1B, .. }))
        {
            if preview.handle_event(event) || preview.is_closed() {
                self.preview = None;
            }
            return;
        }
        // A key press may name the control that has the focus.
        if let UiEvent::Key { vk, ctrl, .. } = event {
            self.handle_key(vk, ctrl);
            return;
        }
        if event.window() != self.form.hwnd as isize {
            return;
        }
        match event {
            UiEvent::Command { id, code, .. } => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    self.handle_command(var, code);
                }
            }
            UiEvent::MenuCommand { id, .. } => self.handle_menu_command(id),
            UiEvent::Notify { id, code, .. } => {
                if self.form.kind_by_control_id(id) == Some(Kind::Tab) {
                    let before = self.residents_shown();
                    self.form.sync_tab_from_control(id);
                    if self.residents_shown() && !before {
                        self.refresh_residents();
                    }
                } else if code as i32 == NM_DBLCLK
                    && let Some(list) = self.form.var_by_control_id(id)
                {
                    self.double_click(list);
                }
            }
            UiEvent::ContextMenu { target, .. } => self.right_click(target),
            UiEvent::AltClick { target, .. } => {
                if let Some(guid) = alt_click(&self.form, self.loaded.as_ref(), target) {
                    self.load_search_result_guid(&guid);
                }
            }
            UiEvent::Close { .. } => {
                self.save_quick_state();
                self.quit = true;
            }
            UiEvent::Destroyed { .. } => self.quit = true,
            _ => {}
        }
    }

    /// `CHECKKEYBOARD` (52123)
    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        if vk == 0x0D {
            // 72872: Enter calculates, but it is also a line of the description.
            let focus = self.form.var_by_hwnd(unsafe { GetFocus() });
            if self.item.is_some() && focus.is_some_and(|var| var != "$IDESC") {
                self.calculate();
            }
            return;
        }
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => self.request_editor(EditorKind::Product),
            0x71 => self.request_editor(EditorKind::Farm),
            0x72 => self.request_editor(EditorKind::Factory),
            0x74 => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x77 => self.open_xml_search_dialog(),
            0x78 => self.import_object(),
            0x79 /* F10 */ => self.export(),
            0x4F /* O */ if ctrl => self.import_object(),
            0x53 /* S */ if ctrl => self.export(),
            _ => {}
        }
    }

    fn right_click(&mut self, target: isize) {
        match self.form.var_by_hwnd(target as HWND) {
            Some(owner @ ("$BTFINDERCUR" | "$DEFTOOLS")) => {
                if let Some(command) = self.form.show_menu_at(owner, true) {
                    self.handle_menu_command(command);
                }
            }
            var => {
                right_click(&self.form, &self.icons(), crate::mouse::ITEM, target);
                self.trigger = crate::trigger_panel::read(&self.form);
                if var == Some("$ISUPPLYAMOUNT") {
                    self.calculate();
                }
            }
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
            scope: AssetPoolScope::Items,
        }
        .command(var, code, &self.trigger);
        let changed = new.is_some();
        if let Some(new) = new {
            self.trigger = new;
        }
        changed
    }

    fn handle_command(&mut self, var: &'static str, code: u16) {
        if self.trigger_command(var, code) {
            return;
        }
        match (code, var) {
            (0, _) => self.handle_click(var),
            (1, "$CBRARITY") => self.draw_icon(),
            (1, "$IACTIONTARGET") => item_form::show_action_target(&self.form),
            // EN_CHANGE (72834)
            (0x0300, "$ISERVICEDISTANCE") => {
                let distance = self.form.text(var);
                self.form
                    .set_enabled_var("$IPOWERDISTANCE", !distance.is_empty());
                if !distance.is_empty() && LINKED_RANGE.get() {
                    self.form.set_text("$IPOWERDISTANCE", &distance);
                }
            }
            // EN_SETFOCUS, EN_KILLFOCUS: a changed supply calculates (72961).
            (0x0100, "$ISUPPLYAMOUNT") => self.supply_before = self.form.text(var),
            (0x0200, "$ISUPPLYAMOUNT") if self.form.text(var) != self.supply_before => {
                self.calculate();
            }
            _ => {}
        }
    }

    fn handle_click(&mut self, var: &str) {
        if let Some(kind) = RESIDENT_LABELS.iter().position(|label| *label == var) {
            self.show_needs(kind);
            return;
        }
        if let Some((button, hidden)) = OBJECT_BUTTONS.into_iter().find(|entry| entry.0 == var) {
            self.pick_object(button, hidden);
            return;
        }
        if let Some(slot) = var.strip_prefix("$BTEXP") {
            self.pick_expedition(slot);
            return;
        }
        let form = &self.form;
        match var {
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$DEFEXPORT" => self.export(),
            "$BTMINIMIZE" => form.minimize(),
            "$BTGETFRESHGUID" => {
                let name = form.text("$INAME");
                if let Some(name) = self.ask("New object:", &name, false) {
                    self.new_object(&name);
                }
            }
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload_current(),
            "$BTHELP" => self.open_help("#itemeditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$BTHELPTARGETLIST" => self.open_help("#targetlist"),
            "$BTHELPORIGINLIST" => self.open_help("#originlist"),
            "$BTHELPINPUT" => self.open_help("#changeinput"),
            "$BTHELPGUILDHOUSEACTIONS" => self.open_help("#addGoods"),
            "$BTHELPPASSIVELIST" => self.open_help("#harbouractivity"),
            "$BTHELPBOOST" => self.open_help("#booster"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => {
                if self.tools().open_translator_dialog() {
                    self.reopen();
                }
            }
            "$BTFINDER" => {
                if let Err(error) = open_external_xml_editor(form.hwnd, &self.resources) {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x40);
                }
            }
            "$BTFINDERCUR" => self.toggle_history(),
            "$DEFTOOLS" => {
                if let Some(command) = form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFPRODUCT" => self.request_editor(EditorKind::Product),
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.import_object(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$CNATETRELAWNEY" | "$CNATEARCTIC" => item_form::show_nate_controls(form),
            "$ILINK" => {
                LINKED_RANGE.set(!LINKED_RANGE.get());
                self.show_link();
            }
            "$BTZEROALL" => {
                if self.yes_no("OK to reset all properties?", 1) == YesNoResult::Yes {
                    item_form::clear(&self.form, &self.resources);
                    self.close_preview();
                }
            }

            // Targets
            "$BTNEWLIST" => {
                self.new_effect_list();
                self.refresh_residents();
            }
            "$BTPEEK" => self.peek_target_list(),
            "$BTADDTARGETGROUP" => {
                let request = QuickRequest {
                    show_unsupported: true,
                    ..QuickRequest::new(
                        "_lEffects;_lEffectsMODs;_lResidents;_tShipYards;_tFarmsAll;_tFarmsMODs;\
                         _tPublicAll;_tPublicMODs;_tFactoriesAll;_tFactoriesMODs",
                        -1,
                    )
                    .multi()
                };
                let picked = self.quick_load(&request);
                if !picked.is_empty() {
                    self.add_objects("$LTARGETLIST", &picked);
                    self.refresh_residents();
                }
            }
            "$BTREMOVETARGET" => {
                form.listview_delete_selected("$LTARGETLIST");
                self.refresh_residents();
            }
            "$BTCLEARTARGET" => {
                form.listview_clear("$LTARGETLIST");
                self.refresh_residents();
            }
            "$BTDEFAULTEFFECTTARGETSGH" => self.default_targets("_lEffectsGuildhouse"),
            "$BTDEFAULTEFFECTTARGETSTH" => self.default_targets("_lEffectsTownhall"),
            "$BTDEFAULTEFFECTTARGETSVH" => self.default_targets("_lEffectsVehicle"),
            "$BTDEFAULTEFFECTTARGETSAG" => self.default_targets("_lEffectsFarms"),
            "$BTDEFAULTEFFECTTARGETSPB" => self.default_targets("_lEffectsPublic"),
            "$BTDEFAULTEFFECTTARGETSHV" => self.default_targets("_lEffectsHeavy"),

            // Origins
            "$BTTRADER" => self.fill_list("$LORIGINSLIST", &TRADERS, "", true),
            "$BTKETEMA" => self.trader(" Ketema "),
            "$BTOLDNATE" => self.trader("old nate "),
            "$BTELI" => self.trader("eli "),
            "$BTBLAKE" => self.trader("blake "),
            "$BTKAHINA" => self.trader("kahina"),
            "$BTADDORIGINGROUP" => {
                let filter = format!("_sResearch;{};RewardItemPool;RewardPool", TRADERS.join(";"));
                let request = QuickRequest {
                    mode: 1,
                    ..QuickRequest::new(&filter, -1).multi()
                };
                let picked = self.quick_load(&request);
                self.add_objects("$LORIGINSLIST", &picked);
            }
            "$BTRESEARCHORIGINLIST" => self.add_research_origin(),
            "$BTREMOVEORIGIN" => form.listview_delete_selected("$LORIGINSLIST"),
            "$BTCLEARORIGIN" => form.listview_clear("$LORIGINSLIST"),

            // Production
            "$BTREPLACEADD" => {
                if let Some(cells) = self.ask_replacement("", "") {
                    self.form.listview_add_row("$LREPLACE", &cells);
                }
            }
            "$BTREPLACEDEL" => form.listview_delete_selected("$LREPLACE"),
            "$BTREPLACECLEAR" => form.listview_clear("$LREPLACE"),
            "$BTREMOVEMODE" => self.switch_remove_mode(),
            "$BTREMOVECLEAR" => {
                form.set_text("$LREMOVE", "");
                form.set_text("$LREMOVEGUID", "");
            }
            "$BTADDITIONAL" => self.add_products(),
            "$BTREMOVEACTIONLIST" => form.listview_delete_selected("$LGUILDHOUSEACTIONS"),
            "$BTCLEARACTIONLIST" => form.listview_clear("$LGUILDHOUSEACTIONS"),
            "$BTCRAFTING" => {
                if autoit_int(&form.text("$ICRAFTAMOUNT")) == 0 {
                    form.set_text("$ICRAFTAMOUNT", "15");
                }
                let amount = form.text("$ICRAFTAMOUNT");
                if let Some((object, amount)) = self.ask_percent("", &amount, false)
                    && !amount.is_empty()
                {
                    let name = self.text_for(&object);
                    self.add_row("$LCRAFTITEMS", &[&name, &amount, &object]);
                }
            }
            "$BTCRAFTREMOVE" => form.listview_delete_selected("$LCRAFTITEMS"),
            "$BTCRAFTCLEAR" => form.listview_clear("$LCRAFTITEMS"),
            "$BTADDPASSIVELIST" => {
                let picked = self.quick_load(&QuickRequest::new(PRODUCTS, 1).multi());
                self.add_objects("$LPASSIVELIST", &picked);
            }
            "$BTDELETEPASSIVELIST" => form.listview_delete_selected("$LPASSIVELIST"),
            "$BTCLEARPASSIVELIST" => form.listview_clear("$LPASSIVELIST"),

            // Residents
            "$BTBOOSTER" => self.choose_boosters(),
            "$BTCALC" => self.calculate(),
            "$BTADDRESBONUS" => {
                let request =
                    QuickRequest::new("_pProductsBasics;_pProductsLuxury;_pProductsMODs", 0);
                for good in self.quick_load(&request.multi()) {
                    self.add_bonus_good(&good);
                }
                self.refresh_residents();
            }
            "$BTDELETERESBONUS" => {
                form.listview_delete_selected("$LRESIDENTBONUS");
                self.refresh_residents();
            }
            "$BTCLEARRESBONUS" => {
                form.listview_clear("$LRESIDENTBONUS");
                self.refresh_residents();
            }
            "$BTNEEDPROVIDEADD" => {
                let percent = format!("{} %", form.text("$INEEDAMOUNT").trim());
                for good in self.quick_load(&QuickRequest::new(PRODUCTS, 3).multi()) {
                    let name = self.text_for(&good);
                    self.add_row("$LNEEDBONUS", &[&name, &percent, &good]);
                }
            }
            "$BTNEEDPROVIDEDEL" => form.listview_delete_selected("$LNEEDBONUS"),
            "$BTNEEDPROVIDECLEAR" => form.listview_clear("$LNEEDBONUS"),

            // Action
            "$BTACTIONBUFF" => {
                if let Some(buff) = self.pick_one("#_tBuff", 3) {
                    self.form.set_text("$IACTIONBUFF", &buff);
                    self.form.set_text("$BTACTIONBUFF", &self.text_for(&buff));
                    self.form.update_tip("$BTACTIONBUFF", &buff);
                    self.open_preview();
                }
            }
            "$BTACTIONBUFFPEEK" => self.open_preview(),
            _ => {}
        }
    }

    fn show_link(&self) {
        let picture = if LINKED_RANGE.get() {
            "bt_link_6x30.bmp"
        } else {
            "bt_link_6x30_d.bmp"
        };
        self.form.set_image("$ILINK", &self.resources, picture);
    }

    fn trader(&self, only: &str) {
        self.fill_list("$LORIGINSLIST", &TRADERS, only, false);
    }

    fn default_targets(&self, folder: &str) {
        self.fill_list("$LTARGETLIST", &[folder], "", false);
    }

    /// Buttons that show an object.
    fn pick_object(&mut self, button: &str, hidden: &str) {
        let request = match button {
            "$BTREPLACEWORKFORCE" => QuickRequest::new("_lWorkforce", 0),
            "$BTADDFERTILITY" => QuickRequest::new("#_lFertility", 0),
            "$LREMOVE" => QuickRequest::new("#_pProduct", 3),
            "$BTPROVIDEPRODUCT" | "$BTPROVIDEBUILDING" => QuickRequest::new(PRODUCTS, 3),
            _ => QuickRequest::new("#_sShips", 3),
        };
        if let Some(guid) = self.quick_load(&request).into_iter().next() {
            self.form.set_text(button, &self.text_for(&guid));
            self.form.set_text(hidden, &guid);
        }
    }

    /// `CHECKEXPEDITION` (51902)
    fn pick_expedition(&mut self, slot: &str) {
        let tools = crate::editor_tools::Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        };
        if let Some(pick) = pick_expedition(&mut self.picker_seam, &tools) {
            let form = &self.form;
            form.set_text(&format!("$BTEXP{slot}"), &pick.label);
            if let Some(attribute) = pick.attribute {
                form.set_text(&format!("$IEXPGUID{slot}"), &attribute);
            }
            form.set_text(&format!("$IEXP{slot}"), pick.amount);
        }
    }

    /// `$BTADDITIONAL` (73444)
    fn add_products(&mut self) {
        let picked = self.quick_load(&QuickRequest::new(PRODUCTS, 1).multi());
        let amount = autoit_int(&self.form.text("$IADDPRODUCT"));
        let amount = if amount == 0 { 1 } else { amount };
        for good in picked {
            let mut cycle = autoit_int(&self.form.text("$ICYCLE"));
            if cycle == 0 || self.form.is_checked("$CRANDOMRATIO") {
                cycle = random_cycle();
            }
            let ratio = format!("{amount}/{cycle}");
            let name = self.text_for(&good);
            self.add_row("$LGUILDHOUSEACTIONS", &[&name, &ratio, &good]);
        }
    }

    /// `$BTREMOVEMODE` (72936): the item adds an input good instead of
    /// removing one.
    fn switch_remove_mode(&mut self) {
        let list = "$LREPLACE";
        let add = autoit_int(&self.form.text("$IREMOVEAMOUNT")) < 0;
        let rows: Vec<usize> = (0..self.form.listview_count(list))
            .filter(|&row| {
                REMOVE_MODE_GOODS.contains(&self.form.listview_cell(list, row, 2).as_str())
            })
            .collect();
        if !add {
            for row in rows.into_iter().rev() {
                self.form.listview_delete_row(list, row);
            }
        } else if rows.is_empty() {
            let mut product = self.form.text("$LREMOVEGUID").trim().to_owned();
            if autoit_int(&product) == 0 {
                product = "1010222".to_owned();
            }
            let name = self.text_for(&product);
            for good in REMOVE_MODE_GOODS {
                self.add_row(list, &[&self.text_for(good), &name, good, &product]);
            }
            self.form.set_text("$LREMOVEGUID", &product);
            self.form.set_text("$LREMOVE", &name);
        }
        self.form
            .set_text("$IREMOVEAMOUNT", if add { "1" } else { "-1" });
        item_form::show_remove_mode(&self.form, &self.resources);
    }

    /// `$BTNEWLIST` (73009): the new list becomes a target of the item.
    fn new_effect_list(&mut self) {
        let mods_root = crate::paths::new_mods_dir(&self.resources);
        let mut options = crate::effectlist_ui::EffectListOptions::new(&self.texts);
        options.loaded = self.loaded.as_ref();
        options.editor_files = self.resources.editor_files.as_deref();
        options.mods_root = Some(mods_root.as_path());
        let created = crate::effectlist_ui::effect_list_dialog(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        );
        if let Some(guid) = created {
            if let Some(loaded) = self.loaded.as_mut() {
                loaded.refresh_mods();
            }
            self.add_objects("$LTARGETLIST", &[guid]);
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
    /// `$BTGETFRESHGUID` (73316). The new item also gets a description of its
    /// own, so the text of the source stays as it is.
    fn new_object(&mut self, name: &str) {
        let guid = self.free_guid(&[]);
        let description = self.free_guid(&[&guid]);
        self.form.set_text("$INAME", name);
        show_guid(&self.form, &guid);
        self.form.set_text("$IGUID_D", &description);
        if let Some(item) = self.item.as_mut() {
            item.own_texts.push(description);
        }
    }

    // Preview ------------------------------------------------------------------

    fn close_preview(&mut self) {
        if let Some(mut preview) = self.preview.take() {
            preview.close();
        }
    }

    /// `PROPSPREVIEW` (72690) for the buff of the item, else the item itself.
    fn open_preview(&mut self) {
        self.close_preview();
        let home = crate::paths::home(&self.resources);
        let enabled = modtool_features::settings::Settings::load(&home)
            .map_or(true, |load| load.settings.item_preview);
        let mut rect = unsafe { std::mem::zeroed() };
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(self.form.hwnd, &mut rect)
        };
        let options = ItemPreviewOptions {
            id: Some(match self.form.text("$IACTIONBUFF").trim() {
                "" => "0".to_owned(),
                buff => buff.to_owned(),
            }),
            position: Some((rect.left + 1024, rect.top + 180)),
            close_param: 1,
            enabled,
            app_dir: Some(home),
            prefer_mods: crate::quickload::quickload_memory().prefer_mods,
            ..Default::default()
        };
        match ItemPreview::open(self.form.hwnd, self.lang, &self.resources, &options) {
            Ok(preview) => self.preview = preview,
            Err(error) => self.warn(&format!("Could not open the item preview: {error}")),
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
                    &self.texts,
                );
            }
            "$M_DEFFERTILITY" => self.tools().open_fertility_dialog(),
            "$M_DEFGLOBAL" => self.tools().open_global_settings_dialog(),
            "$M_DEFWORLDMAPPER" => self.request_editor(EditorKind::WorldMap),
            "$M_DEFGUIDMGR" => self.tools().open_guid_manager_dialog(),
            "$M_DEFEMERGENCY" => self.tools().open_emergency_dialog(),
            "$M_IGNOREMODS" => drop(self.tools().open_ignore_mods()),
            "$M_DEFSPLITTER" => self.tools().open_splitter_dialog(),
            "$M_DEFICONLIB" => self.tools().open_icon_library_dialog(),
            "$M_DEFSETTINGS" => self.open_about_dialog(),
            _ => {}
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
            EditorKind::Item,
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
            let icon = self
                .item
                .as_ref()?
                .editor
                .model
                .standard
                .icon_filename
                .as_ref()?;
            self.icon_path(icon.trim())
                .or_else(|| Some(icon.trim().replace('/', "\\")))
                .filter(|icon| !icon.is_empty())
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
        ACTIVE_PAGE.set(self.form.tab_selected("$TAB1").unwrap_or(0));
        if !self.quick_wiring_enabled() || self.item.is_none() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        let kind = crate::quicksave::QuickSaveKind::Item;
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
        let kind = crate::quicksave::QuickSaveKind::Item;
        let Some(report) = restore_quick(&self.form, &workspace, kind) else {
            return;
        };
        if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
            self.current_icon = Some(icon);
        }
        self.trigger = crate::trigger_panel::read(&self.form);
        crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        show_guid(&self.form, &self.guid());
        // The text number of a new object that was not saved yet.
        let description = self.form.text("$IGUID_D").trim().to_owned();
        if let Some(item) = self.item.as_mut()
            && !self.texts.contains(&description)
        {
            item.own_texts.push(description);
        }
        self.draw_icon();
        item_form::show_remove_mode(&self.form, &self.resources);
        item_form::show_nate_controls(&self.form);
        if self.residents_shown() {
            self.refresh_residents();
        }
        let _ = drain_events();
    }

    /// Close this window and open the same editor again.
    fn reopen(&mut self) {
        self.save_quick_state();
        self.next_editor = Some(EditorKind::Item);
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

    fn open_help(&mut self, anchor: &str) {
        crate::help::show(anchor, self.lang, &self.resources);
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
            .item
            .as_ref()
            .and_then(|item| self.loaded.as_ref()?.find_object(&item.source_guid));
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

    /// `SAVEITEM` (56331)
    fn export(&mut self) {
        if self.form.text("$BTTEMPLATE").trim().is_empty() || self.item.is_none() {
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
            status(&translate(self.lang, "Cancel"), 1000);
            self.export_status = Some("createmod_cancelled: true\nexport_ok: false\n".to_owned());
            return;
        };
        self.export_status = Some(crate::app::create_mod_export_status(&result));
        let app_root = request.export.layout.app_dir().to_path_buf();
        save_tools::after_save(
            self.lang,
            &self.resources,
            &app_root,
            self.loaded.as_mut(),
            &self.texts,
            &result,
            &SavedMod {
                kind: EditorKind::Item,
                guid: &bundle.model.guid,
                name: &bundle.name,
                description_guid: &bundle.description_guid,
                description: &bundle.description,
            },
        );
        if let Some(item) = self.item.as_mut() {
            item.source_guid = bundle.model.guid;
        }
    }

    /// 56357: a changed description gets a text GUID of its own, so the text
    /// of the source object stays as it is.
    fn description_for_export(&mut self) -> String {
        let text = self.form.text("$IDESC");
        let current = self.form.text("$IGUID_D").trim().to_owned();
        let changed = self.item.as_ref().is_some_and(|item| {
            text != item.loaded_description && !item.own_texts.contains(&current)
        });
        if changed {
            let new = self.free_guid(&[&self.guid()]);
            self.form.set_text("$IGUID_D", &new);
            if let Some(item) = self.item.as_mut() {
                item.own_texts.push(new);
            }
        }
        text
    }

    fn build_export(&mut self) -> Result<ExportBundle, String> {
        let description = self.description_for_export();
        // PERFORMSAVECHECKS (55944)
        if save_tools::fill_empty_triggers(&mut self.trigger, &self.texts) {
            crate::trigger_panel::show(&self.form, &self.resources, &self.trigger);
        }
        let mut model = self.read_form().ok_or("no item loaded")?;
        let item = self.item.as_ref().ok_or("no item loaded")?;
        item_form::fill_missing(&self.form, &mut model);
        let guid = model.guid.clone();
        let name = self.form.text("$INAME");
        let description_guid = self.form.text("$IGUID_D").trim().to_owned();
        // 56656
        model.expedition.item_difficulties = Some("Hard".to_owned());
        model.expedition.fluff_text = Some(description_guid.clone());
        for origin in &mut model.origins {
            origin.weight = self.origin_weight(&origin.list_type, origin.weight.as_deref());
        }
        if self.icon_file().is_some() {
            model.standard.icon_filename = Some(product_icon_filename(&name));
        }
        let pool = self.free_guid(&[&guid, &description_guid]);
        let options = ItemSaveOptions {
            new_pool_guid: Some(pool.clone()),
            // A new object is in no list yet.
            known: match guid == item.source_guid {
                true => item.known.clone(),
                false => KnownOrigins::default(),
            },
        };
        let mut document = Document::parse(&item.asset_xml).map_err(|error| error.to_string())?;
        let asset = document.root_element().ok_or("empty asset")?;
        let mut editor = item.editor.clone();
        editor.model = model;
        let report = editor
            .save_node(&mut document, asset, &options)
            .map_err(|error| error.to_string())?;
        let model = editor.model;
        let asset_xml = serialize_asset_xml(&document, asset).map_err(|error| error.to_string())?;

        let author = modtool_author(&self.resources);
        let mut notes = report.warnings;
        let (mut output, lint, triggers) = save_tools::append_export_triggers(
            &modops_wrapper_after(
                ITEM_ANCHOR_GUID,
                &author,
                &guid,
                &asset_xml,
                &report.companion_modops,
            ),
            &ExportTriggers {
                guid: &guid,
                extra_guids: &[description_guid.as_str(), pool.as_str()],
                state: &self.trigger,
                chain_guid: None,
                reset: false,
            },
            &self.texts,
            self.loaded.as_ref(),
            &self.resources,
        )?;
        notes.extend(lint);
        let mut collector = format!("{guid} (object name);{description_guid} (description text);");
        let passive = model.passive_trade.as_ref();
        if passive.is_some_and(|passive| passive.gen_pool.as_ref() == Some(&pool)) {
            collector.push_str(&format!("{pool} (tradelist);"));
        }
        collector.push_str(&triggers);

        // SAVEMODTOOLDATA (57226)
        let goods = passive.iter().flat_map(|passive| &passive.pool_items);
        let modtool = ModToolData {
            item_harbour_activity: goods.filter_map(|good| good.item_link.clone()).collect(),
            item_origins: model
                .origins
                .iter()
                .map(|row| {
                    let weight = row.weight.clone().unwrap_or_default();
                    (row.list_type.clone(), weight)
                })
                .collect(),
            item_craftable: Some((model.nate_trelawney, model.nate_arctic)),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&self.trigger))
        };
        apply_export_modtool_block(
            &mut output,
            LegacyEditor::Item,
            &modtool,
            &author,
            &mut notes,
        );
        let list_names = self.add_effect_lists(&mut output, &model.item_effect.targets)?;
        notes.extend(crate::packaging::validate_export_modops(&output)?);
        Ok(ExportBundle {
            model,
            name,
            description_guid,
            description,
            output,
            modtool,
            author,
            collector,
            list_names,
            notes,
        })
    }

    /// 57232-57249: own effect lists go into the mod, so it works without the
    /// mod of the list. Returns their numbers and names.
    fn add_effect_lists(
        &self,
        output: &mut String,
        targets: &[String],
    ) -> Result<Vec<(String, String)>, String> {
        let Some(files) = self.resources.editor_files.as_deref() else {
            return Ok(Vec::new());
        };
        let mut names = Vec::new();
        let mut document = None;
        for guid in targets.iter().filter(|guid| is_mod_guid(guid)) {
            let folder = files.join("_lEffectsMODs");
            let Some(file) = crate::effectlist_ui::find_guid_xml_in_dir(&folder, guid) else {
                continue;
            };
            let bytes = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
            let list = Document::parse_bytes(&bytes)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            let base = match &mut document {
                Some(base) => base,
                None => {
                    document.insert(Document::parse(output).map_err(|error| error.to_string())?)
                }
            };
            add_file_documents(base, &list).map_err(|error| error.to_string())?;
            names.push((guid.clone(), self.text_for(guid)));
        }
        if let Some(document) = document {
            *output = document.to_string();
        }
        Ok(names)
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
        let guid = &bundle.model.guid;
        let name = match bundle.name.trim() {
            "" => guid,
            _ => &bundle.name,
        };
        let mut export = ExportRequest::new(
            crate::app::export_layout(&app_root, &bundle.author),
            LegacyEditor::Item,
            name.clone(),
            guid.clone(),
        )
        .with_description(bundle.description.clone(), bundle.description_guid.clone())
        .with_region("")
        .with_save_xml(bundle.output.clone());
        export.modtool = bundle.modtool.clone();
        export.icon_source = self.icon_file();
        if !bundle.list_names.is_empty() {
            export
                .languages
                .get_or_insert_default()
                .extra_entries
                .clone_from(&bundle.list_names);
        }
        let mut request = crate::createmod_ui::CreateModRequest::new(export);
        request.collector = bundle.collector.clone();
        crate::app::apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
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
            "editor: Item (Item)\nassets_loaded: {}\ntexts_entries: {}\nmain_child_windows: {}\nmodel: {:?}\n{}",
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
    // For the tests -------------------------------------------------------------

    pub fn test_form(&self) -> &NativeForm {
        &self.form
    }

    pub fn test_model(&self) -> Option<ItemModel> {
        self.read_form()
    }

    pub fn test_trigger(&self) -> &TriggerState {
        &self.trigger
    }

    /// Write `value` into a field as if the user typed it.
    pub fn test_commit(&mut self, var: &'static str, value: &str) {
        self.form.set_text(var, value);
        self.handle_command(var, 0x0300);
    }

    pub fn test_check(&mut self, var: &'static str, checked: bool) {
        self.form.set_checked(var, checked);
        self.handle_command(var, 0);
    }

    pub fn test_click(&mut self, var: &'static str) {
        self.handle_command(var, 0);
    }

    pub fn test_double_click(&mut self, list: &str) {
        self.double_click(list);
    }

    pub fn test_right_click(&mut self, var: &str) {
        if let Some(hwnd) = self.form.hwnd_by_var(var) {
            self.right_click(hwnd as isize);
        }
    }

    /// Empty the item without the question of `$BTZEROALL`.
    pub fn test_clear(&mut self) {
        item_form::clear(&self.form, &self.resources);
    }

    pub fn test_clone(&mut self, name: &str) {
        self.new_object(name);
    }

    pub fn test_export_to(&mut self, path: &Path) -> Option<String> {
        self.opts.auto_save = Some(path.to_path_buf());
        self.export();
        self.opts.auto_save = None;
        fs::read_to_string(path).ok()
    }

    pub fn test_bind_guid(&mut self, guid: &str) -> bool {
        self.load_search_result_guid(guid);
        self.guid() == guid
    }

    /// `(kinds of residents, whether a booster can be chosen)`
    pub fn test_residents(&mut self) -> (usize, bool) {
        self.refresh_residents();
        (self.residents.count(), self.residents.valid())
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

    pub fn test_set_picker_percent(&mut self, object: &str, percent: &str) {
        self.picker_seam.percent = Some((object.to_owned(), percent.to_owned()));
    }

    pub fn test_set_picker_replace(&mut self, source: &str, target: &str) {
        self.picker_seam.replace = Some((source.to_owned(), target.to_owned()));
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

    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }

    pub fn test_quick_load(&mut self) {
        self.load_quick_state();
    }

    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }

    pub fn test_last_create_request(&self) -> Option<&crate::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }
}

/// Name of the research list for an item (73327-73368).
fn research_list(template: &str, item_type: &str, rarity: &str) -> String {
    let template = template.to_lowercase();
    let base = [
        ("guildhouseitem", "Prod"),
        ("harborofficeitem", "Harbour"),
        ("townhallitem", "City"),
        ("vehicleitem", "Harbour"),
        ("shipspecialist", "Harbour"),
    ]
    .into_iter()
    .find(|(name, _)| template.contains(name));
    let Some((_, base)) = base else {
        return "AnimalsHigh".to_owned();
    };
    let kind = match item_type.trim() {
        "Normal" => "Tech",
        "Specialist" => "Talent",
        _ => "",
    };
    format!("{base}{kind}{rarity}")
}

/// `Random(2, 10, 1)`
fn random_cycle() -> i64 {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    2 + time.map_or(0, |time| i64::from(time.subsec_nanos() / 100 % 9))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_lists() {
        let list = research_list("GuildhouseItem", "Specialist", "Epic");
        assert_eq!(list, "ProdTalentEpic");
        let list = research_list("VehicleItem", "Normal", "Rare");
        assert_eq!(list, "HarbourTechRare");
        assert_eq!(
            research_list("CultureItem", "Animal", "Rare"),
            "AnimalsHigh"
        );
    }
}
