//! Item editor (`ITEM_EDITOR`, 72712-73500).
//!
//! As in the original the controls hold the item: loading writes them, saving
//! reads them (see `form.rs` and `lists.rs`). Only what no control
//! holds is kept in [`Item`].

mod booster;
mod commands;
mod form;
mod lists;
mod load;
mod objects;
mod residents;
mod save;
mod testing;
mod windows;

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_anno::splitter::serialize_asset_xml;
use modtool_core::asset_xml::Document;
use modtool_core::autoit::autoit_int;
use modtool_features::editors::{
    MaxResError, get_max_res_for_population, refresh_tab_residents, try_get_max_res,
};
use modtool_features::export::{ExportRequest, ModToolData, product_icon_filename};
use modtool_features::item::{
    ITEM_ANCHOR_GUID, ItemModel, OriginRow, item_handle_calc, read_reward_pool_items,
};
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SendMessageW};

use crate::data::guid_allocator::{GuidAllocator, free_guid_with_extra};
use crate::data::load_helpers::{UsageList, show_guid, usage_lists};
use crate::data::loader::{CatalogLoader, LoadTarget, LoadedCatalog, LoaderEvent, load_object};
use crate::data::mod_export::{base_modtool_data, modtool_author};
use crate::data::quick_files;
use crate::data::save_tools::{self, ExportTriggers, SavedMod};
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::*;
use crate::editors::object_picks::{PickerSeam, pick_quick};
use crate::editors::product::demand::{NEED_POPULATION_GUIDS, needs_for_index};
use crate::editors::trigger_output::AssetPoolScope;
use crate::editors::trigger_state::TriggerState;
use crate::editors::vehicle::{is_mod_guid, modops_wrapper_after};
use crate::program::app::{APP_TITLE, EditorKind, LaunchOptions, open_external_xml_editor};
use crate::program::resources::Resources;
use crate::tables::item::{ITEM_MENUS, ITEM_WINDOW};
use crate::ui::form::{COL_BACKCOLOR, Kind, Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::windows::history::HistoryHost;
use crate::windows::item_preview::ItemPreview;
use crate::windows::popups::Choice;
use crate::windows::popups::{YesNoOptions, YesNoResult, yes_no};
use crate::windows::quickload::QuickRequest;
use crate::windows::search::{FilterXmlResult, find_by_xml};

use booster::{KINDS, Offer, POPULATION_OF_KIND, Residents};
use form::{OBJECT_BUTTONS, RARITIES, RESIDENT_CHECKBOXES};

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
    "$LBLARTISTA",
];
/// Page of the residents on `$TAB1`.
const RESIDENTS_PAGE: usize = 2;
const PRODUCTS: &str = "#_pProducts";
/// Kind of list whose entries have a probability.
const WEIGHTED_POOL: &str = "RewardItemPool";
/// Replaced goods that `$BTREMOVEMODE` sets (72940).
const REMOVE_MODE_GOODS: [&str; 2] = ["1591", "1955"];
const NM_DBLCLK: i32 = -3;
const TCN_SELCHANGE: i32 = -551;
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
    loaded: ItemModel,
    loaded_name: String,
    /// Description as loaded; a changed one gets its own text GUID.
    loaded_description: String,
    /// Text GUIDs that belong to this item only.
    own_texts: Vec<String>,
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
    /// The trigger the game has for the open object.
    game_trigger: TriggerState,
    /// `$RESFIELD` of the target list.
    residents: Residents,
    /// List and row under the mouse.
    hovered: Option<(&'static str, usize)>,
    current_icon: Option<String>,
    preview: Option<ItemPreview>,
    picker_seam: PickerSeam,
    quick_root_override: Option<PathBuf>,
    export_root_override: Option<PathBuf>,
    /// Tests: `Temp/Population` replaced by a folder of the test.
    population_root_override: Option<PathBuf>,
    messages: Messages,
    /// Notices during the quiet load at the start are kept back.
    notices_ready: bool,
    last_create_request: Option<crate::windows::createmod_ui::CreateModRequest>,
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
            form::controls(),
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
        let allocator = crate::data::guid_allocator::guid_allocator_from_options(&opts)?;
        let silent = opts.auto_close_ms.is_some() || opts.exit_after_bind;
        let messages = Messages::new(&resources, lang, silent);
        let mut app = Self {
            opts,
            resources,
            lang,
            form,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            item: None,
            game_trigger: TriggerState::default(),
            trigger: TriggerState {
                bind: crate::editors::trigger_panel::bound(),
                ..TriggerState::default()
            },
            residents: Residents::default(),
            hovered: None,
            current_icon: None,
            preview: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            export_root_override: None,
            population_root_override: None,
            messages,
            notices_ready: false,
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
        app.start_loading();
        if !app.loader.is_loading() {
            app.reveal();
        }
        Ok(app)
    }

    /// 72720-72753 and the resident labels (62582)
    fn initialise_controls(&mut self) {
        let lang = self.lang;
        form::fill_choices(&self.form, lang);
        self.form.set_text("$LBAPPTITLE", "");
        self.form.set_text("$IPRICE", "100000");
        crate::editors::trigger_panel::show(&self.form, &self.resources, &self.trigger);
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
                get_max_res_for_population(&folder, POPULATION_OF_KIND[kind]),
                translate(lang, "Residents"),
                translate(lang, "Click for information")
            );
            self.form.update_tip(label, &tip);
        }
        self.form.select_tab("$TAB1", ACTIVE_PAGE.get());
        let _ = drain_events();
    }

    /// Tool windows shared by all editors.
    fn tools(&self) -> crate::editors::editor_tools::Tools<'_> {
        crate::editors::editor_tools::Tools {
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
            if self.bound_once {
                self.notices_ready = true;
            }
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
        self.preview = None;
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
                            // 44955: reward pools among the origins are bold.
                            let pools = loaded.catalog.assets.iter();
                            let pools = pools.filter(|asset| asset.template == WEIGHTED_POOL);
                            let pools = pools.map(|asset| asset.guid.clone()).collect();
                            self.form.listview_strong_rows("$LORIGINSLIST", 1, pools);
                            self.loaded = Some(loaded);
                            self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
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

    fn warn(&self, message: &str) {
        message_box(self.form.hwnd, message, APP_TITLE, 0x30);
    }

    fn guid(&self) -> String {
        self.form.text("$IGUID").trim().to_owned()
    }

    fn text_for(&self, guid: &str) -> String {
        form::text_for(&self.texts, guid)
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

    fn yes_no(&self, text: &str, mode: i32) -> YesNoResult {
        let options = YesNoOptions {
            text: &translate(self.lang, text),
            cancel: mode == 0,
            ..Default::default()
        };
        yes_no(self.form.hwnd, self.lang, &self.resources, &options)
    }
}
