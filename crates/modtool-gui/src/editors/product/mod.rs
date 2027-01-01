//! Editor of products (`PRODUCT_EDITOR` 71460, `CREATEPRODUCTGUI` 57604).

mod commands;
pub mod demand;
mod demand_panel;
mod form;
mod load;
mod model;
mod save;
mod testing;
#[cfg(test)]
mod tests;
mod warehouse;
mod warehouse_grid;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use modtool_features::export::{ExportRequest, ModToolData, product_icon_filename, region_string};
use modtool_mods::compiler::LegacyEditor;
use windows_sys::Win32::Foundation::HWND;

use crate::data::loader::{CatalogLoader, LoadTarget, LoaderEvent, load_object};
use crate::data::mod_export::*;
use crate::data::quick_files;
use crate::data::related::Relation;
use crate::data::texts::GameTexts;
use crate::editors::editor_tools::*;
use crate::editors::object_picks::*;
use crate::program::app::{
    APP_TITLE, DEFAULT_PRODUCT_GUID, EditorKind, LaunchOptions, open_external_xml_editor,
};
use crate::program::resources::Resources;
use crate::program::session::remember_editor_session;
use crate::tables::product::{PRODUCT_CONTROLS, PRODUCT_MENUS, PRODUCT_WINDOW};
use crate::ui::form::{Lang, translate};
use crate::ui::messages::Messages;
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, status,
};
use crate::windows::history::HistoryHost;
use crate::windows::popups::Choice;
use crate::windows::quickload::QuickRequest;
use crate::windows::search::{FilterXmlResult, find_by_xml};

pub use crate::data::guid_allocator::*;
pub use crate::editors::trigger_state::*;
pub use model::*;
pub use warehouse_grid::*;

pub struct ProductApp {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    messages: Messages,
    loader: CatalogLoader,
    loaded: Option<crate::data::loader::LoadedCatalog>,
    texts: GameTexts,
    model: Option<ProductModel>,
    current_icon: Option<String>,
    demand: Option<demand::PopulationDemandEditor>,
    /// `$MENUARR[0..19]` / `$PRODUCT_WAREHOUSEARR` and `$OFFSET`.
    warehouse: WarehouseGrid,
    warehouse_offset: i32,
    /// Row the grid was last drawn for.
    warehouse_row: Option<(usize, String)>,
    /// `$DEFPOPULATION`: the preview window beside the editor.
    demand_preview: Option<crate::windows::demand_ui::DemandPreviewPanel>,
    picker_seam: PickerSeam,
    quick_root_override: Option<PathBuf>,
    export_root_override: Option<PathBuf>,
    last_create_request: Option<crate::windows::createmod_ui::CreateModRequest>,
    /// `(GUID, text)` of a changed description in the last export
    /// (`ADDTHISTEXT`): exporting again takes no other GUID.
    exported_description: Option<(String, String)>,
    quit: bool,
    started: Instant,
    bound_once: bool,
    load_error_reported: bool,
    next_editor: Option<EditorKind>,
    allocator: Option<GuidAllocator>,
}

impl crate::windows::history::HistoryHost for ProductApp {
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

impl ProductApp {
    pub fn new(opts: LaunchOptions) -> Result<Self, String> {
        let resources = Resources::discover(
            opts.assets.as_deref(),
            opts.res.as_deref(),
            opts.editor_files.as_deref(),
            opts.texts.as_deref(),
            opts.modtool_dir.as_deref(),
        );
        let lang = opts.lang;
        let allocator = guid_allocator_from_options(&opts)?;
        let texts = resources.load_texts(lang).unwrap_or_default();
        let form = form::create_product_form(&resources, lang, opts.manual_guid, opts.x, opts.y)?;
        let silent = opts.auto_close_ms.is_some() || opts.exit_after_bind;
        let messages = Messages::new(&resources, lang, silent);
        // 63092: until a population is chosen
        form.set_text(
            "$PRODPOPLABELS[0]",
            &demand::DemandCategory::SelectPopulation.label(lang),
        );
        let mut app = Self {
            allocator,
            started: Instant::now(),
            opts,
            resources,
            lang,
            form,
            messages,
            loader: CatalogLoader::new(),
            loaded: None,
            texts,
            model: None,
            current_icon: None,
            demand: None,
            warehouse: Default::default(),
            warehouse_offset: 0,
            warehouse_row: None,
            demand_preview: None,
            picker_seam: PickerSeam::default(),
            quick_root_override: None,
            export_root_override: None,
            last_create_request: None,
            exported_description: None,
            quit: false,
            bound_once: false,
            load_error_reported: false,
            next_editor: None,
        };
        app.initialise_product_controls();
        app.start_loading();
        if !app.loader.is_loading() {
            app.reveal();
        }
        Ok(app)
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
        if self.demand.is_some() && self.model.is_some() {
            self.save_demand_values();
        }
        self.demand_preview = None;
        if let Some(path) = &self.opts.dump_report
            && let Err(error) = std::fs::write(path, format!("{:#?}", self.model))
        {
            eprintln!("warning: {}: {error}", path.display());
        }
        remember_editor_session(self.form.hwnd, self.lang);
        self.next_editor
    }

    /// Tool windows shared by all editors.
    pub(super) fn tools(&self) -> crate::editors::editor_tools::Tools<'_> {
        crate::editors::editor_tools::Tools {
            hwnd: self.form.hwnd,
            lang: self.lang,
            resources: &self.resources,
            texts: &self.texts,
            loaded: self.loaded.as_ref(),
        }
    }

    /// Icon drawing with this editor's data.
    pub(super) fn icons(&self) -> crate::editors::object_icon::IconContext<'_> {
        crate::editors::object_icon::IconContext {
            loaded: self.loaded.as_ref(),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        }
    }

    /// An object that `SHOWRELATEDITEMS` and its like offer for `guid`.
    pub(super) fn related_object(&mut self, guid: &str, relation: Relation) -> Option<String> {
        let picked = self.picker_seam.picked.take();
        picked
            .or_else(|| crate::data::related::choose(self.form.hwnd, &self.icons(), guid, relation))
    }

    /// `QUICKLOAD` with this editor's data.
    pub(super) fn quick_load(&mut self, request: &QuickRequest<'_>) -> Vec<String> {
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

    pub(super) fn ask(&mut self, info: &str, default: &str, centred: bool) -> Option<String> {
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
}
