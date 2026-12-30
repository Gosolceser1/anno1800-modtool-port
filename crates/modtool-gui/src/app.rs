//! Product editor application: native Win32 form, AutoIt event semantics, and
//! the new Rust engine (`modtool-core` XML DOM, `modtool-anno` catalog).
//!
//! Ported behavior (AssetEditor.decoded.au3):
//! * `CREATEPRODUCTGUI` (57604-57721) + helper builders, via `form_data`.
//! * `PRODUCT_EDITOR` loop setup (71460-71510) and event cases (71530-71764).
//! * `LOADPRODUCTXML_INTERNAL` / `SAVEPRODUCT` field mapping (`product`).
//! * `HANDLETRIGGERRADIO` (57322-57390), `CHECKTRIGGERRADIO` (52188-52330),
//!   `FINDTRIGGERS` / `IMPORTTRIGGERS` via `trigger_output`/`trigger_ui`
//!   (63313-63519) and the `$PRODPOP*` / `$DEFPOPULATION` demand editor via
//!   `product_demand` (50156-50421, 71543-71710).
//! * `UPDATEPRODUCTUSAGELIST` / warehouse category `QREFRESHLIST`
//!   (50560-50578, 71715-71742).
//! * `QUICKLOAD` (import, warehouse import, warehouse list add, expedition
//!   bonus, population trigger pickers) via `quickload`.
//! * Wave 7a shared pickers (`PickerSeam`, `pick_filter` / `pick_id_cache` /
//!   `pick_guids` / `pick_model` / `pick_object_percent` /
//!   `pick_object_replace` / `pick_trigger_target` + trigger-target helpers):
//!   `$BTOBJID` over `res/cache/product_ids.cache` (`QUICKCHOICE("ID", …)`,
//!   71689-71693) and `$BTFINDPRODUCER` / `$BTFINDCONSUMER`
//!   (`SHOWPRODUCER` / `SHOWCOSUMENTS`, 71667-71670, 43794-43807) via
//!   `catalog_query::show_producer` / `show_consumers` → native picker →
//!   `LOADOBJECT`.  `GENICONLIB` uses the native icon-library dialog and shows
//!   an explicit message when the ModTool directory is missing.
//! * Shell buttons: minimize, close/Exit, help, reload, clone, language
//!   switch, tools menu, history context menu, Import, Export, MOD Creator
//!   (partial), and honest notices for unported editors/dialogs.
//! * **Wave 7b**: `IMPORTOBJECT` (49386–49394) on F9 / Ctrl+O / `$DEFIMPORT`
//!   and XML-search results via `quickload::pick_import_object` (+ preview
//!   variant when `Settings::item_preview`) → `parse_import_guid` →
//!   `LOADOBJECT` (`name->guid` mode-2 text accepted); cross-editor GUID
//!   handoff (`PENDING_LOAD_GUID` / `request_load_guid` /
//!   `take_pending_load_guid` with `template_editor_kind` / `template_for_guid`
//!   including the `_tAll` fallback) from Finder, related items and import;
//!   `DEFSAVE`/`DEFLOAD` quick files (`$DEFCANCEL` and editor switches save,
//!   startup bind loads, sandbox `<settings-app-root>/quicksave`; **gap**:
//!   `DEFLOAD` restores form controls only, the typed model is not refreshed);
//!   first-run `#welcome` help (`settings_ui::welcome_if_due`); startup
//!   orchestration (`startup::run_startup` when `startup_due`) and RAII exit
//!   cleanup (`StartupExitGuard` → `finish_startup_session`: `prepare_exit`
//!   INISAVE with language/appmode/window origin + `Temp/app_running` deletion,
//!   skipped for `--skip-startup`/evidence launches and refusing shipped-tree
//!   paths).
//! * **F14 `CREATEMOD` wired into all five main editors' `$DEFEXPORT`**
//!   (Product 56193, Factory 53700, Farm 54336, Item 57219, Vehicle 59566,
//!   Public 61053): interactive exports open the native `MOD exportieren` /
//!   `Export MOD` dialog (`createmod_ui::open_create_mod`) with a
//!   `CreateModRequest` built from the live model (`build_create_mod_request` /
//!   `test_last_create_request` test seams): name, object/description GUIDs,
//!   save XML, `<ModTool>` data, region, icon, install defaults. The dialog
//!   derives the final folder name (`derive_export_names` / `plan_export`),
//!   asks `Mod exists. Overwrite?` about that final name, runs
//!   `MODGETGUID` → `MODDELETE` wrapper cleanup (61276–61289, 44687–44723),
//!   writes the mod folder under the writable sandbox `new_mods/` (assets.xml,
//!   modtool.tag/desc, texts, icon, modinfo.json), and optionally installs to
//!   `gamepath\mods`. `--auto-save` keeps the raw ModOps XML output for
//!   tests/evidence.
//! * **Product export overwrite defect fixed**: AutoIt `SAVEPRODUCT` called
//!   `ASKOVERWRITE($MODNAME)` at 56187 with the unsuffixed cleaned object name,
//!   before `CREATEMOD` appended the region suffix (`_aw`/`_nw`/`_ar`/`_en`,
//!   53169–53174), so an existing `<name>_aw` folder was not the one checked.
//!   The F14 dialog now checks the final suffixed folder (`_cotton_aw`) and
//!   on Yes reads the old folder's first `Standard/GUID` (`MODGETGUID`) and
//!   removes its `EditorFiles/**/<guid> *..._MOD].xml` wrappers (`MODDELETE`)
//!   before replacing it; declining leaves the folder and wrappers untouched.
//!   Other editors never had the early-`ASKOVERWRITE` defect (they call
//!   `CREATEMOD` directly at 53700/54336/57219/59566/61053, where 53254
//!   already checks the suffixed name).
//! * **`$BTFINDER` / `$BTFINDERCUR`** (58590–58598): `$BTFINDER` opens the
//!   configured external editor (`editor` INI key, default `notepad.exe`) on
//!   `<sandbox>/Temp/export/current/assets.xml` via `ShellExecuteW` (honest
//!   notice when that file has not been generated); `$BTFINDERCUR` opens the
//!   `history_ui` panel over the editor's persistent `$G_HISTORY`
//!   (`History::add` on each load, returned mutations kept). Deviation:
//!   `open_history` is modal (Close hides it) rather than a non-modal toggle.
//! * **F44 About outcome / restart**: maintenance requests (`RELOADAPP`,
//!   65744–65749) run `take_restart_request` (`prepare_restart`: INISAVE +
//!   remove `Temp/app_running`) and request an in-process restart handled by
//!   [`run`]: the editor loop ends, settings/language/resources are re-read,
//!   `run_startup`/cache logic runs again when due, and the same editor is
//!   rebuilt fresh (no `Command`/external process API).
//!
//! # Remaining gaps (honest notices)
//!
//! * Warehouse icon grid `$MENUARR[...]` (`CHECKWAREHOUSE`/`UPDATEWAREHOUSE`)
//!   stays a notice: the per-asset XML icon caches are not shipped in the
//!   recovered distribution.
//! * Product export does not generate the warehouse-list ModOps
//!   (56164–56175). `autoinstallmodels` / `last_*` INI values are not modified
//!   by the Product export path (F14 result values are recorded in
//!   `export_status`).
//! * Farm/Factory/Vehicle/Public requests currently leave
//!   `ExportRequest::model` as `None` (the legacy `$MODEL` argument/FIXMODEL
//!   copy is not wired); Product/Item pass no model in the source either.
//! * `DEFLOAD` restores form controls only; the typed `ProductModel` and
//!   working DOM stay at the currently bound asset until reload/rebind.
//! * QuickLoad opening errors for non-import quick actions still show a notice.
//! * Wins that the original offloaded to `WatchDog.exe`/`ModelView.exe` are not
//!   ported (explicit notices on click).
//!
//! The original logic is executed by the Rust engine; no AutoIt/.NET/old
//! binaries or helper processes are used.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;

use crate::finder_ui::{FinderCatalog, FinderEntry, FinderOptions};
use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::form_data::{PRODUCT_CONTROLS, PRODUCT_MENUS, PRODUCT_WINDOW};
use crate::html_ui::{HtmlCommand, HtmlPanel, HtmlPanelOptions};
use crate::loader::{CatalogLoader, LoaderEvent};
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::picker_support;
use crate::product::{
    CIV_LEVELS, GuidAllocator, MOD_GUID_BASE, PRODUCT_CATEGORIES, ProductField, ProductModel,
    REGION_NAMES, TriggerMode, TriggerState, TriggerTarget, expedition_attribute_for_guid,
    free_guid_with,
};
use crate::quickload::{QuickLoad, QuickLoadEnv};
use crate::resources::Resources;
use crate::texts::GameTexts;
use crate::trigger_output::{TriggerTargetKind, TriggerTargetVars, trigger_target_vars};

/// Which editor window is active. The original destroys the current GUI and
/// creates the selected editor (`DELETEGUIS`, `CREATEFARMGUI`, ...), so the
/// native port runs one editor loop per selection and switches by dropping the
/// current form and starting the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorKind {
    #[default]
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
    Docklands,
    Research,
    WorldMap,
}

/// Window title (`GUICreate("ModTool", ...)`, 57608).
pub const APP_TITLE: &str = "ModTool";
/// Default product GUID (cotton, `1010253`).
pub const DEFAULT_PRODUCT_GUID: &str = "1010253";
/// `$G_MOD_AUTHOR` default (38960).
pub const DEFAULT_AUTHOR: &str = "Pogobuckel";

/// Author for the `<ModTool>` block (`ModToolAuthor`, `$G_MOD_AUTHOR`):
/// `Settings::load(<settings_app_root>)` user name, falling back to
/// [`DEFAULT_AUTHOR`].
pub(crate) fn modtool_author(resources: &Resources) -> String {
    let root = crate::settings_ui::settings_app_root(resources);
    modtool_features::settings::Settings::load(&root)
        .ok()
        .map(|load| load.settings.user_name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_AUTHOR.to_owned())
}

/// Shared `<ModTool>` values for every editor export: `ModToolVersion`
/// (`$G_VERSION`), `ModToolAuthor` and `ModToolTrigger` (`GETTRIGGERS()` plus
/// the eight target fields). Each editor fills its mode-specific fields.
pub(crate) fn base_modtool_data(
    author: &str,
    trigger_state: modtool_features::triggers::TriggerState,
) -> modtool_features::export::ModToolData {
    modtool_features::export::ModToolData {
        version: Some(modtool_features::settings::APP_VERSION.to_owned()),
        author: Some(author.to_owned()),
        trigger_state: Some(trigger_state),
        ..Default::default()
    }
}

/// `SAVEMODTOOLDATA` (48733–48851): replace/insert the `<ModTool>` block of
/// the first `<ModOp>/<Asset>` in `output` and merge its validation lint
/// notes into `notes`. Errors are reported in `notes` and leave `output`
/// unchanged.
pub(crate) fn apply_export_modtool_block(
    output: &mut String,
    editor: modtool_mods::compiler::LegacyEditor,
    data: &modtool_features::export::ModToolData,
    author: &str,
    notes: &mut Vec<String>,
) {
    match crate::quicksave::apply_modtool_data_to_xml(output, editor, data, author) {
        Ok((xml, lint)) => {
            *output = xml;
            notes.extend(lint);
        }
        Err(error) => notes.push(format!("ModTool block not written: {error}")),
    }
}

// ---------------------------------------------------------------------------
// Shared editor pickers (Wave 7a)
// ---------------------------------------------------------------------------

/// One-shot test seam for the modal picker helpers of the five editor apps.
/// It is empty during normal runs; tests store a canned value, invoke the
/// click handler and inspect the committed controls/model/trigger state.
#[derive(Debug, Default)]
pub(crate) struct PickerSeam {
    /// Canned result for the next filter, id-cache, trigger-target, related
    /// item or model chooser call.
    pub picked: Option<String>,
    /// Canned `(object, percent)` result for the next `GETOBJECTPERCENT` call.
    pub percent: Option<(String, String)>,
    /// Canned `(source, target)` result for the next `GETOBJECTREPLACE` call.
    pub replace: Option<(String, String)>,
    /// Canned result for the next `IMPORTOBJECT` picker call.
    pub import: Option<Result<Option<String>, String>>,
    /// When `Some`, `$BTPEEK` stores the GUID rows here instead of opening the
    /// modal read-only contents dialog.
    pub peek_capture: Option<Vec<String>>,
}

/// `picker_support::pick_from_filter` with the one-shot test seam.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pick_filter(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    filter: &str,
    width: i32,
    height: i32,
) -> Option<String> {
    if let Some(guid) = seam.picked.take() {
        return Some(guid);
    }
    picker_support::pick_from_filter(
        parent, lang, resources, texts, title0, title1, filter, width, height,
    )
}

/// `picker_support::pick_from_id_cache` with the one-shot test seam.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pick_id_cache(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    file: &str,
    width: i32,
    height: i32,
) -> Option<String> {
    if let Some(guid) = seam.picked.take() {
        return Some(guid);
    }
    picker_support::pick_from_id_cache(
        parent, lang, resources, texts, title0, title1, file, width, height,
    )
}

/// `picker_support::pick_guids` with the one-shot test seam.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pick_guids(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    title0: &str,
    title1: &str,
    guids: &[String],
    width: i32,
    height: i32,
    sort: bool,
) -> Option<String> {
    if let Some(guid) = seam.picked.take() {
        return Some(guid);
    }
    picker_support::pick_guids(
        parent, lang, resources, texts, title0, title1, guids, width, height, sort,
    )
}

/// `trigger_ui::pick_trigger_target` with the one-shot test seam.
pub(crate) fn pick_trigger_target(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    kind: TriggerTargetKind,
    initial: &str,
) -> Option<String> {
    if let Some(guid) = seam.picked.take() {
        return Some(guid);
    }
    crate::trigger_ui::pick_trigger_target(parent, lang, resources, texts, kind, initial)
}

/// `model_viewer::choose_model` (`GETMODEL`, F55-style `#_lModels` QUICKLOAD)
/// with the one-shot test seam.
pub(crate) fn pick_model(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    initial: Option<&str>,
) -> Option<String> {
    if let Some(guid) = seam.picked.take() {
        return Some(guid);
    }
    crate::model_viewer::choose_model(parent, lang, resources, initial)
}

/// `picker_support::pick_object_percent` (`GETOBJECTPERCENT` F19) returning
/// `(object, percent)` with the one-shot test seam.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pick_object_percent(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    filter: &str,
    object: &str,
    percent: &str,
    show_percent: bool,
) -> Option<(String, String)> {
    if let Some(result) = seam.percent.take() {
        return Some(result);
    }
    picker_support::pick_object_percent(
        parent,
        lang,
        resources,
        texts,
        filter,
        object,
        percent,
        show_percent,
    )
    .map(|result| {
        (
            result.object.trim().to_owned(),
            result.percent.trim().to_owned(),
        )
    })
    .filter(|(object, _)| !object.is_empty())
}

/// `picker_support::pick_object_replace` (`GETOBJECTREPLACE` F20) returning
/// `(source, target)` with the one-shot test seam.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pick_object_replace(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    texts: &GameTexts,
    filter: &str,
    source: &str,
    target: &str,
) -> Option<(String, String)> {
    if let Some(result) = seam.replace.take() {
        return Some(result);
    }
    picker_support::pick_object_replace(parent, lang, resources, texts, filter, source, target)
        .map(|result| {
            (
                result.source.trim().to_owned(),
                result.target.trim().to_owned(),
            )
        })
        .filter(|(source, _)| !source.is_empty())
}

/// Trigger target row of one of the four AutoIt button variables
/// (`$BTTRIGGERUNHIDEPOPULATION` … `$BTTRIGGERUNLOCKOBJECT`).
pub(crate) fn trigger_target_kind_for_var(var: &str) -> Option<TriggerTargetKind> {
    match var {
        "$BTTRIGGERUNHIDEPOPULATION" => Some(TriggerTargetKind::UnhidePopulation),
        "$BTTRIGGERUNLOCKPOPULATION" => Some(TriggerTargetKind::UnlockPopulation),
        "$BTTRIGGERUNHIDEOBJECT" => Some(TriggerTargetKind::UnhideObject),
        "$BTTRIGGERUNLOCKOBJECT" => Some(TriggerTargetKind::UnlockObject),
        _ => None,
    }
}

/// Variable names of one trigger target row (`button`, `amount`, `guid`).
pub(crate) const fn trigger_target_var_names(kind: TriggerTargetKind) -> TriggerTargetVars {
    trigger_target_vars(kind)
}

/// Apply a picked trigger target GUID to the editors' string-based trigger
/// panel state (`CHECKTRIGGERRADIO` 52262–52321): the chosen row gets the
/// GUID with amount `"1"`; object rows copy to the paired row when its GUID
/// was empty, and `$G_BIND_TRIGGERS` copies to the paired row for both
/// object and population pairs. Labels come from `TEXTFORID`.
pub(crate) fn apply_trigger_target_pick(
    state: &crate::product::TriggerState,
    kind: TriggerTargetKind,
    guid: &str,
    texts: &GameTexts,
) -> crate::product::TriggerState {
    let guid = guid.trim();
    if guid.is_empty() {
        return state.clone();
    }
    let label = crate::trigger_ui::trigger_target_label(texts, guid);
    let target = |label: String| crate::product::TriggerTarget {
        label,
        amount: "1".to_owned(),
        guid: guid.to_owned(),
    };
    let bind = state.bind;
    let mut next = state.clone();
    match kind {
        TriggerTargetKind::UnhidePopulation => {
            next.unhide_population = target(label.clone());
            if bind {
                next.unlock_population = target(label);
            }
        }
        TriggerTargetKind::UnlockPopulation => {
            next.unlock_population = target(label.clone());
            if bind {
                next.unhide_population = target(label);
            }
        }
        TriggerTargetKind::UnhideObject => {
            let other_empty = state.unlock_object.guid.trim().is_empty();
            next.unhide_object = target(label.clone());
            if other_empty || bind {
                next.unlock_object = target(label);
            }
        }
        TriggerTargetKind::UnlockObject => {
            let other_empty = state.unhide_object.guid.trim().is_empty();
            next.unlock_object = target(label.clone());
            if other_empty || bind {
                next.unhide_object = target(label);
            }
        }
    }
    next.bind = bind;
    next
}

// ---------------------------------------------------------------------------
// Wave 7b shared helpers: import picker, peek, startup, GUID handoff, quicksave
// ---------------------------------------------------------------------------

/// `IMPORTOBJECT()` (49386–49394): blocking native `QUICKLOAD("", "*", 2, 0,
/// $PARENT)` with the calling editor's `$APPMODE` (1 Product, 2 Farm,
/// 3 Factory, 4 Item, 5 Vehicle, 6 Public) so `QLGETFILEFILTER` opens the
/// matching category (`#_tFarms`, `#_iItems`, ...); the preview strip is
/// enabled when `$G_ITEM_PREVIEW` (`Settings::item_preview`) is on; the
/// one-shot `PickerSeam::import` result is consumed first for tests.
pub(crate) fn pick_import_object_seam(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    loaded: Option<&crate::loader::LoadedCatalog>,
    texts: &GameTexts,
    appmode: i32,
) -> Result<Option<String>, String> {
    if let Some(result) = seam.import.take() {
        return result;
    }
    let preview_enabled = modtool_features::settings::Settings::load(
        &crate::settings_ui::settings_app_root(resources),
    )
    .map(|load| load.settings.item_preview)
    .unwrap_or(true);
    let editor_files = resources.editor_files.as_deref();
    let hook = move |quickload: &mut crate::quickload::QuickLoad,
                     env: &crate::quickload::QuickLoadEnv<'_>| {
        if quickload.appmode != appmode.clamp(1, 6) {
            quickload.set_appmode(appmode, env);
        }
        false
    };
    if preview_enabled {
        crate::quickload::pick_import_object_preview_with(
            parent,
            lang,
            resources,
            editor_files,
            loaded,
            texts,
            hook,
        )
    } else {
        crate::quickload::pick_import_object_with(
            parent,
            lang,
            resources,
            editor_files,
            loaded,
            texts,
            hook,
        )
    }
}

/// Extract the GUID from a QuickLoad result (`mode != 0` returns
/// `name->guid`, e.g. `QUICKLOAD("", "*", 2, 0, …)` for `IMPORTOBJECT`).
pub(crate) fn parse_import_guid(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let tail = text.rsplit("->").next().unwrap_or(text);
    let tail = tail.rsplit(';').next().unwrap_or(tail).trim();
    (!tail.is_empty()).then(|| tail.to_owned())
}

/// GUID column rows for `TRACELISTFROMLV($LISTVIEW, 0)` (53011–53033): the
/// selected rows when any are selected, otherwise all rows; blank cells are
/// skipped.
pub(crate) fn traced_list_rows(form: &NativeForm, list_var: &str, column: usize) -> Vec<String> {
    let count = form.listview_count(list_var);
    if count == 0 {
        return Vec::new();
    }
    let selected = form.listview_selected_rows(list_var);
    let rows: Vec<usize> = if selected.is_empty() {
        (0..count).collect()
    } else {
        selected
    };
    let mut out = Vec::new();
    for row in rows {
        let cell = form.listview_cell(list_var, row, column).trim().to_owned();
        if !cell.is_empty() {
            out.push(cell);
        }
    }
    out
}

/// Store the `$BTPEEK` rows in the test seam instead of opening the modal
/// `QUICKCHOICE` contents dialog. Returns `true` when captured.
pub(crate) fn capture_peek_rows(seam: &mut PickerSeam, rows: &[String]) -> bool {
    if let Some(capture) = seam.peek_capture.as_mut() {
        *capture = rows.to_vec();
        return true;
    }
    false
}

/// `DEFSAVE` with the `quicksave` `QuickControl` tip validation: AutoIt
/// tooltips may contain line breaks (e.g. Public build-menu button tips
/// `name\r\ntemplate\r\nguid`, Item resident-bonus tips), while
/// `QuickControl::validate` rejects CR/LF in the serialized tip field. Save
/// with those tips temporarily flattened to single lines, then restore the
/// live tooltip text (`_WINCONTROLS_LOAD` ignores saved tips anyway).
pub(crate) fn save_form_quick_compat(
    form: &NativeForm,
    workspace: &crate::quicksave::QuickSaveWorkspace,
    kind: crate::quicksave::QuickSaveKind,
    current_icon: impl Into<String>,
) -> Result<crate::quicksave::QuickSaveReport, String> {
    let mut restored: Vec<(&'static str, String)> = Vec::new();
    for spec in form.specs {
        if spec.var.is_empty() {
            continue;
        }
        let Some(tip) = form.tip_text(spec.var) else {
            continue;
        };
        if tip.contains('\r') || tip.contains('\n') {
            let one_line = tip.replace("\r\n", " ").replace(['\r', '\n'], " ");
            form.update_tip(spec.var, &one_line);
            restored.push((spec.var, tip));
        }
    }
    let result = crate::quicksave::save_form_quick(form, workspace, kind, current_icon);
    for (var, tip) in restored {
        form.update_tip(var, &tip);
    }
    result
}

/// Writable quicksave workspace root (`<settings_app_root>/quicksave`, where
/// `QuickSaveWorkspace` writes `Temp/<editor>.quick`). Never the shipped tree.
pub(crate) fn quick_workspace(
    resources: &Resources,
    root_override: Option<&Path>,
) -> crate::quicksave::QuickSaveWorkspace {
    crate::quicksave::QuickSaveWorkspace::new(
        root_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| crate::settings_ui::settings_app_root(resources).join("quicksave")),
    )
}

/// Map a main editor kind to its `DEFSAVE`/`DEFLOAD` quick-save family.
pub(crate) fn quick_kind_for_editor(kind: EditorKind) -> Option<crate::quicksave::QuickSaveKind> {
    use crate::quicksave::QuickSaveKind;
    match kind {
        EditorKind::Product => Some(QuickSaveKind::Product),
        EditorKind::Farm => Some(QuickSaveKind::Farm),
        EditorKind::Factory => Some(QuickSaveKind::Factory),
        EditorKind::Item => Some(QuickSaveKind::Item),
        EditorKind::Vehicle => Some(QuickSaveKind::Vehicle),
        EditorKind::Public => Some(QuickSaveKind::Public),
        EditorKind::Docklands | EditorKind::Research | EditorKind::WorldMap => None,
    }
}

/// `FileDelete($APPTEMP & "<editor>*.quick")` (`LOADOBJECT`, 72113–72163):
/// delete the main quick file and ListView sidecars of one editor family.
pub(crate) fn clear_quick_kind(
    workspace: &crate::quicksave::QuickSaveWorkspace,
    kind: crate::quicksave::QuickSaveKind,
) -> Result<usize, String> {
    let temp_dir = workspace.temp_dir();
    let metadata = match fs::symlink_metadata(&temp_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("cannot read {}: {error}", temp_dir.display())),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Ok(0);
    }
    let stem = kind.file_stem().to_ascii_lowercase();
    let mut entries: Vec<PathBuf> = fs::read_dir(&temp_dir)
        .map_err(|error| format!("cannot list {}: {error}", temp_dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    let mut removed = 0usize;
    for path in entries {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.starts_with(&stem) || !lower.ends_with(".quick") {
            continue;
        }
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        fs::remove_file(&path)
            .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
        removed += 1;
    }
    Ok(removed)
}

/// Quick-save control class name (`_WINCONTROLS_COMMON` adapter order).
fn quick_class_for_kind(kind: crate::form::Kind) -> &'static str {
    use crate::form::Kind;
    match kind {
        Kind::Label | Kind::Pic => "Static",
        Kind::Button | Kind::Checkbox | Kind::Radio | Kind::Group => "Button",
        Kind::Input | Kind::Edit => "Edit",
        Kind::Combo => "ComboBox",
        Kind::ComboBoxEx => "ComboBoxEx32",
        Kind::ListView => "SysListView32",
        Kind::Tab => "SysTabControl32",
        Kind::Updown => "msctls_updown32",
        Kind::TabItem | Kind::Dummy => "",
    }
}

/// `(class_name, 1-based class instance, spec instance address)` of `var` in
/// the live form's quick-save enumeration order. Inputs/statics are preferred
/// when a variable names both a hidden input and a button (`$IGUID`).
fn quick_key_for_var(form: &NativeForm, var: &str) -> Option<(&'static str, u32, &'static str)> {
    let mut counts: HashMap<&'static str, u32> = HashMap::new();
    let mut fallback = None;
    for (index, spec) in form.specs.iter().enumerate() {
        if form.controls.get(index).copied().flatten().is_none() {
            continue;
        }
        let class_name = quick_class_for_kind(spec.kind);
        if class_name.is_empty() {
            continue;
        }
        let count = counts.entry(class_name).or_insert(0);
        *count += 1;
        if spec.var == var {
            let key = (class_name, *count, spec.instance);
            if matches!(
                spec.kind,
                crate::form::Kind::Input | crate::form::Kind::Edit | crate::form::Kind::Label
            ) {
                return Some(key);
            }
            if fallback.is_none() {
                fallback = Some(key);
            }
        }
    }
    fallback
}

/// The `$IGUID` value saved in a quick-save file, matched through the live
/// form's `$IGUID` control key.
fn quick_saved_guid(
    form: &NativeForm,
    save: &crate::quicksave::QuickSave,
) -> Option<(String, String)> {
    let (class_name, instance, address) = quick_key_for_var(form, "$IGUID")?;
    let saved = save
        .controls
        .iter()
        .find(|control| control.class_name == class_name && control.instance == instance)?
        .text
        .trim()
        .to_owned();
    let live = form.text(address).trim().to_owned();
    Some((saved, live))
}

/// Startup `DEFLOAD()` (72073–72089) into a freshly bound editor form:
/// consume `Temp/<editor>.quick` and apply it with `apply_quick_state`.
/// A quick file whose saved `$IGUID` belongs to another object is consumed and
/// discarded (same effect as `LOADOBJECT` clearing stale quick files). Missing
/// quick files return `Ok(None)`.
pub(crate) fn load_startup_quick(
    form: &NativeForm,
    workspace: &crate::quicksave::QuickSaveWorkspace,
    kind: crate::quicksave::QuickSaveKind,
) -> Result<Option<crate::quicksave::ApplyQuickReport>, String> {
    let Some(save) = crate::quicksave::consume_quick(workspace, kind)? else {
        return Ok(None);
    };
    if let Some((saved_guid, live_guid)) = quick_saved_guid(form, &save)
        && !saved_guid.is_empty()
        && !live_guid.is_empty()
        && saved_guid != live_guid
    {
        return Ok(None);
    }
    Ok(Some(crate::quicksave::apply_quick_state(form, &save)))
}

static PENDING_LOAD_GUID: Mutex<Option<String>> = Mutex::new(None);

/// Queue `guid` for the next editor created by [`run`] (cross-editor
/// `LOADOBJECT` handoff; paired with the current editor's `request_editor`).
pub fn request_load_guid(guid: &str) {
    let guid = guid.trim();
    if guid.is_empty() {
        return;
    }
    *PENDING_LOAD_GUID
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(guid.to_owned());
}

/// Take the queued cross-editor load GUID, if any.
pub fn take_pending_load_guid() -> Option<String> {
    PENDING_LOAD_GUID
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// Serialize tests that exercise the process-global pending GUID handoff.
#[cfg(test)]
pub(crate) fn lock_pending_load_guid_for_test() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Set by an editor whose F44 About dialog requested `RELOADAPP`
/// (65744–65749). [`run`] consumes it, aborts the current editor loop and
/// restarts the engine in-process (never via `Command`/`ShellExecute` on the
/// legacy executable).
static IN_PROCESS_RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Request an in-process restart from [`run`] (the calling editor must quit).
pub(crate) fn request_in_process_restart() {
    IN_PROCESS_RESTART_REQUESTED.store(true, Ordering::SeqCst);
}

/// Consume the in-process restart request.
pub(crate) fn take_in_process_restart() -> bool {
    IN_PROCESS_RESTART_REQUESTED.swap(false, Ordering::SeqCst)
}

/// Apply an F44 [`crate::settings_ui::AboutOutcome`]: when maintenance
/// requested `RELOADAPP`, run the backend `take_restart_request` (INISAVE +
/// remove `Temp/app_running`, `prepare_restart`) and arm the in-process
/// restart; returns `true` when the caller editor must quit and let [`run`]
/// rebuild it. Errors are reported through `notice` and leave the flag clear.
pub(crate) fn apply_about_outcome(
    resources: &Resources,
    outcome: &crate::settings_ui::AboutOutcome,
    mut notice: impl FnMut(&str),
) -> bool {
    if !outcome.restart_requested {
        return false;
    }
    let app_dir = crate::settings_ui::settings_app_root(resources);
    match crate::settings_ui::take_restart_request(outcome, &app_dir) {
        Ok(Some(_restart)) => {
            request_in_process_restart();
            true
        }
        Ok(None) => false,
        Err(error) => {
            notice(&format!(
                "Could not prepare the in-process restart; continue without restarting: {error}"
            ));
            false
        }
    }
}

/// Template of `guid`: loaded catalog asset (effective template, else declared)
/// or `EditorFiles/_tAll/<guid> [*.xml]` root `<Template>` fallback.
pub(crate) fn template_for_guid(
    loaded: Option<&crate::loader::LoadedCatalog>,
    editor_files: Option<&Path>,
    guid: &str,
) -> Option<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return None;
    }
    if let Some(loaded) = loaded
        && let Some(asset) = loaded
            .catalog
            .assets
            .iter()
            .find(|asset| asset.guid == guid)
    {
        for candidate in [&asset.effective_template, &asset.template] {
            let template = candidate.trim();
            if !template.is_empty() {
                return Some(template.to_owned());
            }
        }
    }
    template_from_tall(editor_files, guid)
}

fn template_from_tall(editor_files: Option<&Path>, guid: &str) -> Option<String> {
    let dir = editor_files?.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let prefix = format!("{guid} [");
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".xml"))
        })
        .collect();
    paths.sort();
    for path in paths {
        let Ok(contents) = fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(document) = modtool_core::asset_xml::Document::parse(&contents)
            && let Some(root) = document.root_element()
            && let Some(template) = document
                .descendants_named(root, "Template")
                .find_map(|node| document.text_content(node))
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        {
            return Some(template);
        }
        for line in contents.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("<Template>") {
                let value = rest.split("</Template>").next().unwrap_or(rest).trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

/// `EDITORFROMTEMPLATE` (47306-47338): the editor whose `$__TEMPLATES_*` list
/// holds this template. Any other template opens nowhere, as in the original.
pub(crate) fn template_editor_kind(template: &str) -> Option<EditorKind> {
    const KINDS: [EditorKind; 6] = [
        EditorKind::Product,
        EditorKind::Farm,
        EditorKind::Factory,
        EditorKind::Item,
        EditorKind::Vehicle,
        EditorKind::Public,
    ];
    let template = template.trim();
    crate::quickload::EDITOR_TEMPLATES
        .iter()
        .position(|list| list.contains(&template))
        .map(|index| KINDS[index])
}

/// If `guid` belongs to another one of the five main editors, return that
/// editor kind (caller queues the GUID with [`request_load_guid`] and asks the
/// loop to switch). `current` is the editor performing the lookup.
pub(crate) fn cross_editor_kind_for_guid(
    loaded: Option<&crate::loader::LoadedCatalog>,
    editor_files: Option<&Path>,
    guid: &str,
    current: EditorKind,
) -> Option<EditorKind> {
    let template = template_for_guid(loaded, editor_files, guid)?;
    let kind = template_editor_kind(&template)?;
    (kind != current).then_some(kind)
}

/// True when [`run`] should execute the startup orchestration before entering
/// the editor loop: normal interactive launches only; `--skip-startup`, the
/// evidence/test helpers and `--no-load` skip it.
pub(crate) fn startup_due(options: &LaunchOptions) -> bool {
    !options.skip_startup
        && !options.no_load
        && options.auto_close_ms.is_none()
        && !options.exit_after_bind
        && options.dump_report.is_none()
        && options.auto_save.is_none()
}

/// `SHOWFIRSTRUN` (54998–55007 / 43059–43064): when `no_welcome` is missing or
/// stale, `settings_ui::welcome_if_due` writes the marker and returns the
/// `#welcome` help target.
pub(crate) fn welcome_anchor_if_due_at(app_dir: &Path, lang: Lang) -> Option<String> {
    let language = match lang {
        Lang::German => modtool_features::translation::Language::German,
        Lang::English => modtool_features::translation::Language::English,
    };
    match crate::settings_ui::welcome_if_due(app_dir, language) {
        Ok(Some(outcome)) => outcome
            .target
            .fragment()
            .or_else(|| Some("#welcome".to_owned())),
        Ok(None) => None,
        Err(error) => {
            eprintln!("warning: welcome marker failed: {error}");
            None
        }
    }
}

pub(crate) fn welcome_anchor_if_due(resources: &Resources, lang: Lang) -> Option<String> {
    welcome_anchor_if_due_at(&crate::settings_ui::settings_app_root(resources), lang)
}

/// Map a main editor to its persisted `appmode` (`INISAVE` 55061). The
/// Docklands/Research/WorldMap editors have no legacy `$APPMODE_*` value and
/// keep the loaded value.
pub(crate) fn app_mode_for_editor(kind: EditorKind) -> Option<modtool_features::settings::AppMode> {
    use modtool_features::settings::AppMode;
    match kind {
        EditorKind::Product => Some(AppMode::Product),
        EditorKind::Farm => Some(AppMode::Farm),
        EditorKind::Factory => Some(AppMode::Factory),
        EditorKind::Item => Some(AppMode::Item),
        EditorKind::Vehicle => Some(AppMode::Vehicle),
        EditorKind::Public => Some(AppMode::Public),
        EditorKind::Docklands | EditorKind::Research | EditorKind::WorldMap => None,
    }
}

fn ui_language(lang: Lang) -> modtool_features::translation::Language {
    match lang {
        Lang::German => modtool_features::translation::Language::German,
        Lang::English => modtool_features::translation::Language::English,
    }
}

fn path_is_within(path: &Path, base: &Path) -> bool {
    let absolute_path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let absolute_base = std::path::absolute(base).unwrap_or_else(|_| base.to_path_buf());
    absolute_path.starts_with(&absolute_base)
}

/// True when `app_dir` lies inside the read-only shipped `ModTool_5.5/` tree
/// (the same guard as `startup::guard_writable_app_dir`). Startup exit cleanup
/// must never rewrite shipped files.
pub(crate) fn is_shipped_app_dir(app_dir: &Path, resources: &Resources) -> bool {
    if let Some(shipped) = &resources.modtool_dir
        && path_is_within(app_dir, shipped)
    {
        return true;
    }
    if let Some(workspace) = &resources.workspace_root
        && path_is_within(app_dir, &workspace.join("ModTool_5.5"))
    {
        return true;
    }
    false
}

/// Writable `@ScriptDir` for F14 `CREATEMOD` exports: test override or the
/// settings sandbox root (never the read-only shipped tree).
pub(crate) fn export_app_root(resources: &Resources, override_root: Option<&Path>) -> PathBuf {
    override_root
        .map(Path::to_path_buf)
        .unwrap_or_else(|| crate::settings_ui::settings_app_root(resources))
}

/// Export layout rooted at `app_root` with the session author/version and the
/// persisted `$G_MODTOOL_FIRST` sorter preference.
pub(crate) fn export_layout(
    app_root: &Path,
    author: &str,
) -> modtool_features::export::ExportLayout {
    let modtool_first = modtool_features::settings::Settings::load(app_root)
        .map(|load| load.settings.modtool_first)
        .unwrap_or(true);
    modtool_features::export::ExportLayout::new(app_root)
        .with_author(author)
        .with_version(modtool_features::settings::APP_VERSION)
        .with_modtool_first(modtool_first)
}

/// Seed `<app_root>/res/modtool.tag` from the read-only shipped `res/` (never
/// the reverse) so `CREATEMODTAG` has its `[ModTool]` header.
pub(crate) fn ensure_export_resources(
    resources: &Resources,
    app_root: &Path,
) -> Result<(), String> {
    if is_shipped_app_dir(app_root, resources) {
        return Err(format!(
            "refusing to export into the read-only shipped ModTool tree: {}",
            app_root.display()
        ));
    }
    let target = app_root.join("res").join("modtool.tag");
    if target.is_file() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let seed = resources
        .res_dir
        .as_ref()
        .map(|res| res.join("modtool.tag"))
        .filter(|path| path.is_file());
    match seed {
        Some(seed) => fs::copy(&seed, &target)
            .map(|_| ())
            .map_err(|error| format!("cannot copy {}: {error}", seed.display())),
        None => fs::write(&target, b"[ModTool]\r\n")
            .map_err(|error| format!("cannot write {}: {error}", target.display())),
    }
}

/// Fill the F14 install defaults from `AssetEditor.ini` (`autoinstall`,
/// `backup_mods`, `gamepath\mods` → `$GGANNOPATH\mods`). The caller builds the
/// rest of the request with `CreateModRequest::new`.
pub(crate) fn apply_create_mod_install_defaults(
    request: &mut crate::createmod_ui::CreateModRequest,
    resources: &Resources,
    app_root: &Path,
) {
    let settings = modtool_features::settings::Settings::load(app_root)
        .map(|load| load.settings)
        .or_else(|_| {
            modtool_features::settings::Settings::load(&crate::settings_ui::settings_app_root(
                resources,
            ))
            .map(|load| load.settings)
        })
        .unwrap_or_default();
    request.install.auto_install = settings.auto_install;
    request.install.backup_existing = settings.backup_mods;
    request.install.mods_dir = crate::paths::install_dir(resources);
}

/// Model file of asset `guid` (`OUTPUTMODEL` / `XGETMODELSTRING`,
/// 54613–54667): the loaded catalog first, then the `EditorFiles/_tAll` cache.
pub(crate) fn model_path_for_guid(
    loaded: Option<&crate::loader::LoadedCatalog>,
    editor_files: Option<&Path>,
    guid: &str,
) -> Option<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return None;
    }
    loaded
        .and_then(|loaded| {
            let (record_index, asset) = loaded
                .catalog
                .assets
                .iter()
                .enumerate()
                .find(|(_, asset)| asset.guid == guid)?;
            let node = loaded.index.node_for_record(record_index, asset)?;
            loaded
                .document
                .path_text(
                    node,
                    &["Values", "Object", "Variations", "Item", "Filename"],
                )
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        })
        .or_else(|| crate::vehicle::model_filename_for_guid(editor_files, guid))
}

/// Model file written in the exported asset (first ModOp of the save XML).
fn exported_model_path(save: &modtool_features::export::SaveXml) -> Option<String> {
    let modtool_features::export::SaveXml::Inline(xml) = save else {
        return None;
    };
    let document = modtool_core::asset_xml::Document::parse(xml).ok()?;
    let operation = document.child(document.root_element()?, "ModOp")?;
    document
        .path_text(
            operation,
            &[
                "Asset",
                "Values",
                "Object",
                "Variations",
                "Item",
                "Filename",
            ],
        )
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// `CREATEMOD` 53278 → `FIXMODEL`: package the exported object's model.
///
/// The files come from the ModTool `modgraphics` folder. An original game model
/// that was never extracted there is left out: the game already has it. A
/// custom model is always requested, so a missing file is reported.
pub(crate) fn attach_export_model(
    request: &mut crate::createmod_ui::CreateModRequest,
    resources: &Resources,
    app_root: &Path,
    zero_terrain_height: bool,
) {
    let Some(model) = exported_model_path(&request.export.save) else {
        return;
    };
    let normalized = model.replace('\\', "/");
    let custom = normalized.contains("modgraphics");
    let relative = normalized.replace("modgraphics", "graphics");
    let source = [
        Some(app_root.join("modgraphics")),
        crate::icon_ui::resolve_modgraphics_dir(resources),
    ]
    .into_iter()
    .flatten()
    .find(|root| root.join(&relative).is_file());
    if source.is_none() && !custom {
        return;
    }
    request.export.layout.model_source_dir = source;
    let mut fix = modtool_features::export::ModelRequest::new(normalized);
    fix.zero_terrain_height = zero_terrain_height;
    request.export.model = Some(fix);
    request.install.model_is_original = !custom;
}

/// `$BTFINDER` (58596–58598): `Run($G_EDITOR & " ""Temp\export\current\assets.xml""")`.
/// Opens the configured external editor (`AssetEditor.ini` `editor`, default
/// `notepad.exe`) on the writable sandbox's current export XML via
/// `ShellExecuteW("open", editor, "\"<path>\"")`. The port does not yet
/// materialize `Temp/export/current/assets.xml` during editing, so a missing
/// file returns an honest notice instead of silently failing like `Run`.
pub(crate) fn open_external_xml_editor(owner: HWND, resources: &Resources) -> Result<(), String> {
    let app_dir = crate::settings_ui::settings_app_root(resources);
    let path = app_dir
        .join("Temp")
        .join("export")
        .join("current")
        .join("assets.xml");
    if !path.is_file() {
        return Err(format!(
            "XML editor target not found: {} (Temp\\export\\current\\assets.xml is not generated by this port yet)",
            path.display()
        ));
    }
    let settings = modtool_features::settings::Settings::load(&app_dir)
        .map(|load| load.settings)
        .unwrap_or_default();
    let editor = if settings.editor.trim().is_empty() {
        "notepad.exe".to_owned()
    } else {
        settings.editor.clone()
    };
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file = wide(&editor);
    let parameters = wide(&format!("\"{}\"", path.display()));
    let code = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            owner,
            operation.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            1, /* SW_SHOWNORMAL */
        )
    };
    if code as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "ShellExecuteW could not start '{editor}' for {} (code {})",
            path.display(),
            code as isize
        ))
    }
}

/// Status lines recorded after the F14 dialog closes with a result.
pub(crate) fn create_mod_export_status(result: &crate::createmod_ui::CreateModResult) -> String {
    format!(
        "createmod_ok: true\nexport_ok: true\nexport_path: {}\nexport_mod_name: {}\nexport_folder_name: {}\nexport_files: {}\nexport_texts_files: {}\nexport_replaced: {}\nexport_overwritten_guid: {}\nexport_removed_wrappers: {}\nexport_auto_install_models: {}\nexport_warnings: {:?}\nexport_notes: {:?}\n",
        result.mod_dir.display(),
        result.mod_name,
        result.folder_name,
        result.files.len(),
        result.texts_files,
        result.replaced_existing,
        result.overwritten_guid.as_deref().unwrap_or(""),
        result.removed_wrappers,
        result.auto_install_models,
        result.warnings,
        result.notes
    )
}

/// `EXITAPP` (61313–61323) session close for launches where
/// `startup::run_startup` ran: reload `AssetEditor.ini`, persist the session
/// values (`lang_gui` from the active UI language, `lang` when the UI language
/// changed, `appmode` from the active editor, and the live window origin
/// tracked like `WM_MOVE` 66033–66040), then call `prepare_exit` (INISAVE
/// 55055–55107 + `Temp/app_running` deletion 61318).
///
/// The 924-byte observed exit snapshot (`AssetEditor.ini-final`) differs from
/// the 923-byte startup shape in `lang_gui=0`/`lang=english`/`appmode=6`/
/// `screenX=2633`/`screenY=73`/`autoinstallmodels=1`; this helper propagates
/// the first five from the live session, while `autoinstallmodels` and
/// `last_*` stay whatever the loaded INI / export flow saved (CREATEMOD's
/// model checkbox and per-editor last-GUID tracking are not wired into these
/// exports). Paths inside the shipped `ModTool_5.5/` tree are refused.
pub(crate) fn finish_startup_session(
    app_dir: &Path,
    resources: &Resources,
    lang: Lang,
    editor: EditorKind,
    window_origin: Option<(i32, i32)>,
) -> Result<modtool_features::settings::ExitPlan, String> {
    if is_shipped_app_dir(app_dir, resources) {
        return Err(format!(
            "refusing to write exit configuration into the read-only shipped ModTool tree: {}",
            app_dir.display()
        ));
    }
    let load = modtool_features::settings::Settings::load(app_dir).map_err(|error| {
        format!(
            "cannot load AssetEditor.ini from {}: {error}",
            app_dir.display()
        )
    })?;
    let mut settings = load.settings;
    if let Some(value) = take_auto_install_models() {
        settings.auto_install_models = value;
    }
    let language = ui_language(lang);
    let language_changed = settings.language != language;
    settings.language = language;
    if language_changed {
        // GUISWITCHLANG (52947–52948) switches both UI and game language.
        settings.game_language =
            modtool_features::translation::GameLanguage::from_language(language);
    }
    if let Some(mode) = app_mode_for_editor(editor) {
        settings.app_mode = mode;
    }
    if let Some((x, y)) = window_origin {
        settings.window_x = x;
        settings.window_y = y;
    }
    modtool_features::settings::prepare_exit(&mut settings, app_dir).map_err(|error| {
        // Even when INISAVE fails, never leave the crash marker behind.
        let _ = modtool_features::settings::clear_app_running(app_dir);
        format!("exit cleanup failed for {}: {error}", app_dir.display())
    })
}

/// Last F14 `$G_AUTOINSTALLMODELS` committed by Save (`CreateModResult`),
/// persisted into the exit INI by [`finish_startup_session`].
static AUTO_INSTALL_MODELS_STATE: Mutex<Option<bool>> = Mutex::new(None);

/// Record the F14 dialog's committed `auto_install_models` checkbox.
pub(crate) fn remember_auto_install_models(value: bool) {
    if let Ok(mut guard) = AUTO_INSTALL_MODELS_STATE.lock() {
        *guard = Some(value);
    }
}

fn take_auto_install_models() -> Option<bool> {
    AUTO_INSTALL_MODELS_STATE
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

#[derive(Debug, Clone, Copy)]
struct SessionObservation {
    lang: Lang,
    window_origin: Option<(i32, i32)>,
}

static SESSION_OBSERVATION: Mutex<Option<SessionObservation>> = Mutex::new(None);

fn hwnd_origin(hwnd: HWND) -> Option<(i32, i32)> {
    if hwnd.is_null() {
        return None;
    }
    let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
    if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) } != 0 {
        Some((rect.left, rect.top))
    } else {
        None
    }
}

/// Called at the end of each main editor's `run_loop`: remember the live
/// window origin (`WM_MOVE` 66033–66040: `$G_GUI_X`/`$G_GUI_Y`) and active UI
/// language for [`StartupExitGuard`].
pub(crate) fn remember_editor_session(hwnd: HWND, lang: Lang) {
    if let Ok(mut guard) = SESSION_OBSERVATION.lock() {
        *guard = Some(SessionObservation {
            lang,
            window_origin: hwnd_origin(hwnd),
        });
    }
}

fn take_editor_session() -> Option<SessionObservation> {
    SESSION_OBSERVATION
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

/// RAII guard for launches where `startup::run_startup` ran: on every exit
/// path from [`run`] (normal close, editor switch error, `?` failure) it saves
/// the exit INI and removes `Temp/app_running` via [`finish_startup_session`].
struct StartupExitGuard {
    app_dir: PathBuf,
    resources: Resources,
    lang: Lang,
    editor: EditorKind,
    window_origin: Option<(i32, i32)>,
    armed: bool,
}

impl StartupExitGuard {
    fn new(app_dir: PathBuf, resources: Resources, lang: Lang, editor: EditorKind) -> Self {
        Self {
            app_dir,
            resources,
            lang,
            editor,
            window_origin: None,
            armed: true,
        }
    }

    fn observe_session(&mut self) {
        if let Some(observation) = take_editor_session() {
            self.lang = observation.lang;
            if observation.window_origin.is_some() {
                self.window_origin = observation.window_origin;
            }
        }
    }

    fn set_editor(&mut self, editor: EditorKind) {
        self.editor = editor;
    }
}

impl Drop for StartupExitGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.armed = false;
        if let Err(error) = finish_startup_session(
            &self.app_dir,
            &self.resources,
            self.lang,
            self.editor,
            self.window_origin,
        ) {
            eprintln!("warning: {error}");
        }
    }
}

/// Command-line options (`--assets`, `--guid`, `--lang`, ...).
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// Editor selected on the command line (`--editor product|farm|factory`).
    pub editor: EditorKind,
    pub assets: Option<PathBuf>,
    pub res: Option<PathBuf>,
    pub editor_files: Option<PathBuf>,
    pub texts: Option<PathBuf>,
    pub modtool_dir: Option<PathBuf>,
    pub lang: Lang,
    pub guid: Option<String>,
    pub manual_guid: bool,
    pub no_load: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Test/evidence helper: close the app after this many milliseconds.
    pub auto_close_ms: Option<u64>,
    /// Test/evidence helper: write a native-control inspection report here.
    pub dump_report: Option<PathBuf>,
    /// Test/evidence helper: exit as soon as the catalog has been bound.
    pub exit_after_bind: bool,
    /// Test/evidence helper: Save-As target that bypasses the native file
    /// dialog (the real Save-As dialog is used when this is not set).
    pub auto_save: Option<PathBuf>,
    /// Test/evidence helper: show the shared Extras window after binding.
    pub show_extras: bool,
    /// Test/evidence helper: select an Extras tab page after binding.
    pub extras_tab: Option<usize>,
    /// `--skip-startup`: skip the `_STARTUP` / `INILOAD` orchestration even on
    /// an interactive launch (evidence flags skip it automatically).
    pub skip_startup: bool,
    /// Internal: startup reported `welcome_due`; the first editor opens the
    /// `#welcome` help panel (`SHOWFIRSTRUN`, 54998–55007).
    pub welcome_help: bool,
    /// Creator name for registered new-asset GUID allocation (updated Anno
    /// Mod Loader GUID range registry, e.g. `Vadim` → `2000100000–2000100999`).
    /// `None` keeps the legacy ModTool 5.5 allocation base `1400000000`.
    pub creator: Option<String>,
    /// Anno 1800 GUID range registry markdown (`anno-mods/GuidRanges`
    /// `1800/guids.md`) used together with `--creator`.
    pub guid_registry: Option<PathBuf>,
}

pub(crate) struct Prompt {
    pub(crate) form: NativeForm,
    #[allow(dead_code)]
    pub(crate) message: String,
    pub(crate) value: String,
    pub(crate) done: bool,
    pub(crate) accepted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum QuickAction {
    CloneObject,
    WarehouseImport,
    WarehouseAdd,
    ExpeditionSlot(usize),
    TriggerTarget(&'static str),
    DemandConsumer,
    DemandResidentsMax,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuOwner {
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoiceAction {
    StorageLevel,
}

/// Everything `SAVEPRODUCT` renders before writing the mod folder.
#[derive(Debug, Clone)]
struct ProductExportBundle {
    model: ProductModel,
    output: String,
    modtool_data: modtool_features::export::ModToolData,
    author: String,
    notes: Vec<String>,
    is_new: bool,
}

pub struct App {
    opts: LaunchOptions,
    resources: Resources,
    lang: Lang,
    form: NativeForm,
    loader: CatalogLoader,
    loaded: Option<crate::loader::LoadedCatalog>,
    texts: GameTexts,
    model: Option<ProductModel>,
    current_icon: Option<String>,
    /// `$PRODPOP*` population/demand editor state (`product_demand`).
    demand: Option<crate::product_demand::PopulationDemandEditor>,
    /// `$MENUARR[0..19]` / `$PRODUCT_WAREHOUSEARR` and `$OFFSET`.
    warehouse: crate::product::WarehouseGrid,
    warehouse_offset: i32,
    /// Row the grid was last drawn for.
    warehouse_row: Option<(usize, String)>,
    /// `$DEFPOPULATION` non-modal Demand Preview panel (F57).
    demand_preview: Option<crate::demand_ui::DemandPreviewPanel>,
    quickload: Option<QuickLoad>,
    quick_action: Option<QuickAction>,
    choice: Option<crate::choice::QuickChoice>,
    choice_action: Option<ChoiceAction>,
    prompt: Option<Prompt>,
    prompt_action: Option<QuickAction>,
    /// In-process native help panel (`INFOBOX` → `HtmlPanel`, F49).
    help_panel: Option<HtmlPanel>,
    /// One-shot test seam for the modal picker helpers.
    picker_seam: PickerSeam,
    /// Persistent `$G_HISTORY` stack (`HISTADDTHIS` on every load).
    history: modtool_features::history::History,
    /// Test/evidence override for the writable quicksave workspace root.
    quick_root_override: Option<PathBuf>,
    /// Test seam: writable `@ScriptDir` for Product mod-folder exports.
    export_root_override: Option<PathBuf>,
    /// Last F14 `CREATEMOD` request built by an export (test seam).
    last_create_request: Option<crate::createmod_ui::CreateModRequest>,
    /// `(GUID, text)` allocated for a changed description by the last export
    /// (`ADDTHISTEXT`), so exporting again does not allocate another GUID.
    exported_description: Option<(String, String)>,
    quit: bool,
    started: Instant,
    bound_once: bool,
    report_written: bool,
    load_error_reported: bool,
    next_editor: Option<EditorKind>,
    allocator: Option<GuidAllocator>,
    _menu_owner: MenuOwner,
}

/// Build the optional registered-range GUID allocator from `--creator` and
/// `--guid-registry` (both required together).
pub fn guid_allocator_from_options(opts: &LaunchOptions) -> Result<Option<GuidAllocator>, String> {
    match (&opts.creator, &opts.guid_registry) {
        (None, None) => Ok(None),
        (Some(creator), Some(registry)) => GuidAllocator::load(registry, creator).map(Some),
        (Some(_), None) => {
            Err("--creator requires --guid-registry <path-to-1800-guids.md>".to_owned())
        }
        (None, Some(_)) => Err("--guid-registry requires --creator <registered name>".to_owned()),
    }
}

/// Editor that opens when `closed` ends without choosing another one.
///
/// Docklands, Research and the world mapper never change `$APPMODE` (72244-72265,
/// 73773), so closing them brings back the editor they were opened from.
/// Closing a main editor ends the program.
fn editor_after_close(closed: EditorKind, main: Option<EditorKind>) -> Option<EditorKind> {
    match app_mode_for_editor(closed) {
        Some(_) => None,
        None => main,
    }
}

/// Run the native application. Returns once the user closes the window.
///
/// Selecting another editor in the sidebar (or F1/F2/F3) drops the current
/// form and starts the selected editor, mirroring the original's
/// `DELETEGUIS` + `CREATE*GUI` switch.
pub fn run(options: LaunchOptions) -> Result<(), String> {
    let mut options = options;
    let _ = take_editor_session();
    let _ = take_in_process_restart();
    let _ = take_auto_install_models();
    let mut exit_guard: Option<StartupExitGuard> = None;
    let mut first_editor = true;
    let mut main_editor: Option<EditorKind> = None;
    'run: loop {
        if startup_due(&options) {
            let resources = Resources::discover(
                options.assets.as_deref(),
                options.res.as_deref(),
                options.editor_files.as_deref(),
                options.texts.as_deref(),
                options.modtool_dir.as_deref(),
            );
            let app_dir = crate::settings_ui::settings_app_root(&resources);
            let startup_options =
                crate::startup::StartupOptions::new(std::ptr::null_mut(), &resources)
                    .with_app_dir(&app_dir);
            match crate::startup::run_startup(std::ptr::null_mut(), &startup_options) {
                Ok(outcome) => {
                    if outcome.cancelled {
                        return Ok(());
                    }
                    crate::startup::apply_startup_language(&mut options, &outcome);
                    if first_editor && outcome.welcome_due {
                        options.welcome_help = true;
                    }
                    // Startup wrote Temp/app_running (42987–42989): every exit
                    // path below must save the exit INI and remove the marker.
                    exit_guard = Some(StartupExitGuard::new(
                        app_dir,
                        resources,
                        options.lang,
                        options.editor,
                    ));
                }
                Err(error) => {
                    message_box(
                        std::ptr::null_mut(),
                        &format!("Startup failed: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                    return Err(error);
                }
            }
        } else if !first_editor {
            // In-process restart without startup (evidence/test launches):
            // re-read the saved settings and apply the UI language.
            let resources = Resources::discover(
                options.assets.as_deref(),
                options.res.as_deref(),
                options.editor_files.as_deref(),
                options.texts.as_deref(),
                options.modtool_dir.as_deref(),
            );
            let app_dir = crate::settings_ui::settings_app_root(&resources);
            if let Ok(load) = modtool_features::settings::Settings::load(&app_dir) {
                options.lang = match load.settings.language {
                    modtool_features::translation::Language::German => Lang::German,
                    _ => Lang::English,
                };
            }
        }
        loop {
            let mut editor_options = options.clone();
            editor_options.welcome_help = first_editor && options.welcome_help;
            first_editor = false;
            let next = match editor_options.editor {
                EditorKind::Product => App::new(editor_options)?.run_loop(),
                EditorKind::Farm => crate::building_app::BuildingApp::new(
                    editor_options,
                    crate::building::BuildingKind::Farm,
                )?
                .run_loop(),
                EditorKind::Factory => crate::building_app::BuildingApp::new(
                    editor_options,
                    crate::building::BuildingKind::Factory,
                )?
                .run_loop(),
                EditorKind::Item => crate::item_app::ItemApp::new(editor_options)?.run_loop(),
                EditorKind::Vehicle => {
                    crate::vehicle_app::VehicleApp::new(editor_options)?.run_loop()
                }
                EditorKind::Public => crate::public_app::PublicApp::new(editor_options)?.run_loop(),
                EditorKind::Docklands => {
                    crate::docklands_app::DocklandsApp::new(editor_options)?.run_loop()
                }
                EditorKind::Research => {
                    crate::research_app::ResearchApp::new(editor_options)?.run_loop()
                }
                EditorKind::WorldMap => {
                    crate::worldmap_app::WorldMapApp::new(editor_options)?.run_loop()
                }
            };
            if let Some(guard) = exit_guard.as_mut() {
                guard.observe_session();
            }
            let next = next.or_else(|| {
                let test_launch = options.exit_after_bind || options.auto_close_ms.is_some();
                (!test_launch)
                    .then(|| editor_after_close(options.editor, main_editor))
                    .flatten()
            });
            if app_mode_for_editor(options.editor).is_some() {
                main_editor = Some(options.editor);
            }
            match next {
                Some(editor) => {
                    if let Some(guard) = exit_guard.as_mut() {
                        guard.set_editor(editor);
                    }
                    options.editor = editor;
                    options.guid = take_pending_load_guid();
                }
                None => {
                    let _ = take_pending_load_guid();
                    if take_in_process_restart() {
                        // `RELOADAPP` (65744–65749) requested from F44: drop the
                        // old exit guard, re-run startup/cache logic as needed
                        // and rebuild the same editor fresh in-process (no
                        // external process/Command).
                        options.welcome_help = false;
                        exit_guard = None;
                        continue 'run;
                    }
                    return Ok(());
                }
            }
        }
    }
}

impl App {
    /// Icon drawing with this editor's data.
    fn icons(&self) -> crate::object_icon::IconContext<'_> {
        crate::object_icon::IconContext {
            loaded: self.loaded.as_ref(),
            resources: &self.resources,
            texts: &self.texts,
            lang: self.lang,
        }
    }

    fn new(opts: LaunchOptions) -> Result<Self, String> {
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
        let form = create_product_form(&resources, lang, opts.manual_guid, opts.x, opts.y)?;
        let mut app = Self {
            allocator,
            started: Instant::now(),
            opts,
            resources,
            lang,
            form,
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
            quickload: None,
            quick_action: None,
            choice: None,
            choice_action: None,
            prompt: None,
            prompt_action: None,
            help_panel: None,
            picker_seam: PickerSeam::default(),
            history: modtool_features::history::History::new(),
            quick_root_override: None,
            export_root_override: None,
            last_create_request: None,
            exported_description: None,
            quit: false,
            bound_once: false,
            report_written: false,
            load_error_reported: false,
            next_editor: None,
            _menu_owner: MenuOwner::Main,
        };
        app.initialise_product_controls();
        app.form.show();
        if app.opts.welcome_help
            && let Some(anchor) = welcome_anchor_if_due(&app.resources, app.lang)
        {
            app.open_help(&anchor);
        }
        app.start_loading();
        Ok(app)
    }

    /// Initial control state from `PRODUCT_EDITOR` (71460-71510):
    /// categories, civ levels, default texts, trigger radio and combos.
    fn initialise_product_controls(&mut self) {
        let categories: Vec<String> = PRODUCT_CATEGORIES
            .iter()
            .map(|guid| self.texts.text_for_id(guid))
            .collect();
        self.form
            .combo_set_items("$CBCATEGORYPRODUCT", &categories, Some(0));
        let civ: Vec<String> = CIV_LEVELS.iter().map(|level| (*level).to_owned()).collect();
        self.form.combo_set_items("$CBCIVLEVEL", &civ, Some(0));
        self.form.set_text("$INAME", "New product");
        self.form
            .set_text("$IDESC", "A new product. Unknown features.");
        self.apply_trigger_mode(TriggerMode::Always);
        self.form.set_text("$LBAPPTITLE", "");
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

    fn run_loop(&mut self) -> Option<EditorKind> {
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
        // Close child dialogs cleanly if the main window is going away.
        if let Some(quickload) = self.quickload.take() {
            drop(quickload);
        }
        if let Some(choice) = self.choice.take() {
            drop(choice);
        }
        if let Some(prompt) = self.prompt.take() {
            drop(prompt);
        }
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        if self.demand.is_some() && self.model.is_some() {
            // SAVEDEMANDVALUES(0) before leaving the editor (71753 / 71758).
            self.save_demand_values(true);
        }
        self.demand_preview = None;
        // Always leave a native inspection report when --dump-report was given.
        self.write_report();
        remember_editor_session(self.form.hwnd, self.lang);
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
                        self.bind_default_product();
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

    fn bind_default_product(&mut self) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let requested = self
            .opts
            .guid
            .clone()
            .or_else(|| std::env::var("MODTOOL_GUID").ok())
            .unwrap_or_else(|| DEFAULT_PRODUCT_GUID.to_owned());
        let record_index = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == requested)
            .or_else(|| {
                loaded.catalog.assets.iter().position(|asset| {
                    asset.template == "Product" || asset.effective_template == "Product"
                })
            });
        let Some(record_index) = record_index else {
            return;
        };
        let guid = loaded.catalog.assets[record_index].guid.clone();
        self.load_product_record(record_index, &guid, true);
        if self.model.is_some() {
            self.load_quick_state();
        }
    }

    fn load_product_record(&mut self, record_index: usize, guid: &str, quiet_errors: bool) {
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let editor_files = self.resources.editor_files.clone();
        match ProductModel::load(
            loaded,
            record_index,
            editor_files.as_deref(),
            &self.texts,
            self.lang,
        ) {
            Ok(model) => {
                self.current_icon = None;
                let _ = self.history.add(&model.guid);
                self.model = Some(model);
                self.bound_once = true;
                self.sync_form_from_model();
                self.refresh_demand_panel();
                let _ = guid;
            }
            Err(error) => {
                if !quiet_errors {
                    message_box(
                        self.form.hwnd,
                        &format!("Could not load asset {guid}: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Model -> form synchronisation
    // -----------------------------------------------------------------

    /// Selecting a list draws its products (71642: `UPDATEWAREHOUSE(-1)`).
    fn select_warehouse_row(&mut self) {
        let row = self.form.listview_selected("$LPRODUCTLISTS").map(|index| {
            let cells = self.form.listview_cells("$LPRODUCTLISTS", index, 3);
            (index, cells.get(1).cloned().unwrap_or_default())
        });
        if row.is_none() || row == self.warehouse_row {
            return;
        }
        self.warehouse_row = row;
        self.update_warehouse(-1);
    }

    /// `UPDATEWAREHOUSE($OFFSET)` (57565-57603).
    fn update_warehouse(&mut self, offset: i32) {
        let cells = self
            .form
            .listview_selected("$LPRODUCTLISTS")
            .map(|index| self.form.listview_cells("$LPRODUCTLISTS", index, 3))
            .unwrap_or_default();
        let cell = |column: usize| cells.get(column).cloned().unwrap_or_default();
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        let payload = crate::product::warehouse_list_products_from_catalog(loaded, &cell(1));
        // Icons, backdrops and tooltips are drawn below by `IconContext`.
        let update = self.warehouse.update_warehouse(
            &cell(1),
            payload,
            &self.form.text("$IGUID"),
            &cell(2),
            offset,
            &|guid| self.texts.text_for_id(guid),
            &|_| crate::product::WarehouseProductLookup::default(),
        );
        self.warehouse_offset = update.offset as i32;
        self.draw_warehouse();
    }

    fn draw_warehouse(&self) {
        let current = self.current_icon_path().unwrap_or_default();
        let current_guid = self.form.text("$IGUID");
        for (index, slot) in self.warehouse.slots.iter().enumerate() {
            let var = format!("$MENUARR[{index}]");
            match slot {
                Some(slot) => {
                    let icons = self.icons();
                    icons.set_png(
                        &self.form,
                        &var,
                        &slot.product_guid,
                        crate::object_icon::DEFAULT_BACKDROP,
                    );
                    // `$DEFCURRENT = 1`: a new product shows `$CURRENTICON`.
                    if slot.product_guid == current_guid
                        && icons.icon_file(&slot.product_guid).is_none()
                    {
                        icons.set_icon_file(
                            &self.form,
                            &var,
                            &current,
                            crate::object_icon::DEFAULT_BACKDROP,
                        );
                    }
                }
                None => {
                    self.icons()
                        .set_res_png(&self.form, &var, "bt_empty_default.bmp");
                    self.form.update_tip(&var, "");
                }
            }
        }
    }

    /// `CHECKWAREHOUSE` (57552-57564): insert the product before the clicked
    /// one (column `Pos`).
    fn click_warehouse_slot(&mut self, slot: usize) {
        let Some(row) = self.form.listview_selected("$LPRODUCTLISTS") else {
            return;
        };
        let guid = self
            .warehouse
            .slot_button_data(slot)
            .unwrap_or_default()
            .to_owned();
        self.form.listview_set_cell("$LPRODUCTLISTS", row, 2, &guid);
        self.sync_warehouse_model_from_listview();
        self.update_warehouse(self.warehouse_offset);
    }

    /// Mouse wheel over the grid scrolls by one row (71519-71541).
    fn wheel(&mut self, steps: i32, x: i32, y: i32) {
        if !(1137..1400).contains(&x) || !(125..360).contains(&y) {
            return;
        }
        let count = self.warehouse.products.len() as i32;
        let offset = if steps > 0 {
            if self.warehouse_offset <= 0 {
                return;
            }
            (self.warehouse_offset - 5).max(0)
        } else {
            if self.warehouse_offset + 5 >= count {
                return;
            }
            self.warehouse_offset + 5
        };
        self.update_warehouse(offset);
    }

    fn sync_form_from_model(&mut self) {
        let Some(model) = self.model.clone() else {
            return;
        };
        // Combo: insert items in $LPRODCATEGORIES order; select matching GUID.
        let categories: Vec<String> = model
            .category_options
            .iter()
            .map(|option| option.label.clone())
            .collect();
        let category_index = model
            .category_options
            .iter()
            .position(|option| option.guid == model.category_guid)
            .or_else(|| category_index_from_label(&model, &self.texts))
            .unwrap_or(0);
        self.form
            .combo_set_items("$CBCATEGORYPRODUCT", &categories, Some(category_index));
        let civ_index = model
            .civ_options
            .iter()
            .position(|item| item == &model.civ_level)
            .unwrap_or(0);
        self.form
            .combo_set_items("$CBCIVLEVEL", &model.civ_options, Some(civ_index));

        // Standard object.
        self.form.set_text("$IGUID", &model.guid);
        self.form.set_bk_color_var(
            "$IGUID",
            Some(if model.is_mod_guid() {
                15_843_084
            } else {
                14_340_007
            }),
        );
        self.form.set_text("$IGUID_D", &model.description_guid);
        self.form.set_text("$INAME", &model.name);
        self.form.set_text("$IDESC", &model.description);
        self.form.set_text("$IPRICE", &model.price);
        self.form.set_text("$ISTORAGELEVEL", &model.storage_level);
        self.form.set_text("$BTOBJID", &model.object_id);
        self.form.set_text("$BTTEMPLATE", &model.template);
        // UPDATEICON: background blend target is back_factory.bmp; the real
        // icon would come from modgraphics/<IconFilename> (not shipped in the
        // recovered distribution, like the original fallback).
        self.icons()
            .update_icon(&self.form, &model.icon_filename, "back_factory.bmp");

        // Regions / production / logistics checkboxes.
        let region_vars = ["$CMODERATE", "$CCOLONY01", "$CARCTIC", "$CAFRICA"];
        for (index, var) in region_vars.iter().enumerate() {
            self.form.set_checked(var, model.regions[index]);
        }
        let prod_vars = [
            "$CMODERATEPROD",
            "$CCOLONY01PROD",
            "$CARCTICPROD",
            "$CAFRICAPROD",
        ];
        for (index, var) in prod_vars.iter().enumerate() {
            self.form.set_checked(var, model.production_regions[index]);
        }
        self.form.set_checked("$CLOGRAIL", model.rail);
        self.form.set_checked("$CLOGSTREET", model.street);
        self.form.set_checked("$CLOGSTRATEGIC", model.strategic);
        self.form.set_checked("$CISABSTRACT", model.abstract_good);

        // Expedition.
        self.form.set_text("$IEXPBASEMORALE", &model.morale);
        for index in 0..6 {
            let slot = &model.expedition[index];
            let n = index + 1;
            self.form.set_text(&format!("$BTEXP{n}"), &slot.label);
            self.form.set_text(&format!("$IEXP{n}"), &slot.amount);
            self.form
                .set_text(&format!("$IEXPGUID{n}"), &slot.attribute);
        }

        // Warehouse list rows.
        self.form.listview_clear("$LPRODUCTLISTS");
        for row in &model.warehouse_rows {
            self.form.listview_add_row(
                "$LPRODUCTLISTS",
                &[row.list.clone(), row.id.clone(), row.pos.clone()],
            );
        }
        if !model.warehouse_rows.is_empty() {
            self.form.listview_select("$LPRODUCTLISTS", 0);
        }
        self.warehouse_row = None;
        self.select_warehouse_row();

        // Trigger state + HANDLETRIGGERRADIO.
        self.apply_trigger_mode(model.trigger.mode);
        self.sync_trigger_values(&model.trigger);
        self.form.set_image(
            "$BTTRIGGERBIND",
            &self.resources,
            if model.trigger.bind {
                "bt_trigger_bind.bmp"
            } else {
                "bt_trigger_bind_d.bmp"
            },
        );
        // LBAPPTITLE is the original status label; after a successful bind it
        // is empty, like _CREATEIMAGELIST does.
        self.form.set_text("$LBAPPTITLE", "");
    }

    /// Reproduce `HANDLETRIGGERRADIO` (57322-57390) for the four radio modes.
    fn apply_trigger_mode(&mut self, mode: TriggerMode) {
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
                for var in pop_controls.iter().rev() {
                    self.form.set_visible_var(var, false);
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

    fn sync_trigger_values(&mut self, trigger: &TriggerState) {
        let pairs: [(&str, &str, &str, &TriggerTarget); 4] = [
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

    // -----------------------------------------------------------------
    // Form -> model commits (editing)
    // -----------------------------------------------------------------

    fn commit_var(&mut self, var: &str, is_combo: bool) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let text = self.form.text(var);
        match var {
            "$INAME" => model.name = text,
            "$IDESC" => model.description = text,
            "$IPRICE" => model.price = text,
            "$IEXPBASEMORALE" => model.morale = text,
            "$IEXP1" | "$IEXP2" | "$IEXP3" | "$IEXP4" | "$IEXP5" | "$IEXP6" => {
                if let Ok(index) = var[5..].parse::<usize>() {
                    if (1..=6).contains(&index) {
                        model.expedition[index - 1].amount = text;
                    }
                }
            }
            "$CBCATEGORYPRODUCT" => {
                if is_combo {
                    if let Some(index) = self.form.combo_selected(var) {
                        if let Some(guid) = PRODUCT_CATEGORIES.get(index) {
                            model.category_guid = (*guid).to_owned();
                        }
                    }
                }
            }
            "$CBCIVLEVEL" => {
                if is_combo {
                    if let Some(index) = self.form.combo_selected(var) {
                        if let Some(level) = CIV_LEVELS.get(index) {
                            model.civ_level = (*level).to_owned();
                        }
                    }
                }
            }
            "$CMODERATE" => model.regions[0] = self.form.is_checked(var),
            "$CCOLONY01" => model.regions[1] = self.form.is_checked(var),
            "$CARCTIC" => model.regions[2] = self.form.is_checked(var),
            "$CAFRICA" => model.regions[3] = self.form.is_checked(var),
            "$CMODERATEPROD" => model.production_regions[0] = self.form.is_checked(var),
            "$CCOLONY01PROD" => model.production_regions[1] = self.form.is_checked(var),
            "$CARCTICPROD" => model.production_regions[2] = self.form.is_checked(var),
            "$CAFRICAPROD" => model.production_regions[3] = self.form.is_checked(var),
            "$CLOGRAIL" => model.rail = self.form.is_checked(var),
            "$CLOGSTREET" => model.street = self.form.is_checked(var),
            "$CLOGSTRATEGIC" => model.strategic = self.form.is_checked(var),
            "$CISABSTRACT" => model.abstract_good = self.form.is_checked(var),
            _ => {}
        }
    }

    fn commit_trigger_target(&mut self, var: &str, value: &str) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let target = match var {
            "$ITRIGGERUNHIDEPOPULATION" => &mut model.trigger.unhide_population,
            "$ITRIGGERUNLOCKPOPULATION" => &mut model.trigger.unlock_population,
            "$ITRIGGERUNHIDEOBJECT" => &mut model.trigger.unhide_object,
            "$ITRIGGERUNLOCKOBJECT" => &mut model.trigger.unlock_object,
            _ => return,
        };
        target.amount = value.to_owned();
    }

    // -----------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------

    fn dispatch(&mut self, event: UiEvent) {
        if self.prompt.is_some() {
            self.dispatch_prompt(event);
            return;
        }
        if self.quickload.is_some() {
            self.dispatch_quickload(event);
            return;
        }
        if self.choice.is_some() {
            self.dispatch_choice(event);
            return;
        }
        if let Some(panel) = self.demand_preview.as_mut() {
            if panel.is_panel_event(&event) {
                let done = panel.handle_event(event);
                if done || panel.done() {
                    self.demand_preview = None;
                }
                return;
            }
        }
        if self.dispatch_help(event) {
            return;
        }
        self.dispatch_main(event);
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
        if !choice.handle_event(event) {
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
            Some(ChoiceAction::StorageLevel) => {
                // PRODUCT_EDITOR 71694–71697: $ISTORAGELEVEL = "Building" | "Area".
                self.form.set_text("$ISTORAGELEVEL", &value);
                if let Some(model) = self.model.as_mut() {
                    model.storage_level = value;
                }
            }
            None => {}
        }
    }

    /// Open `QUICKCHOICE` for the Product editor storage-level button
    /// (PRODUCT_EDITOR 71694–71697).
    fn open_choice(&mut self, action: ChoiceAction) {
        let (title, subtitle, entries): (String, String, Vec<String>) = match action {
            ChoiceAction::StorageLevel => (
                "Set".to_owned(),
                "Storage".to_owned(),
                vec!["Building".to_owned(), "Area".to_owned()],
            ),
        };
        let params = crate::choice::QuickChoiceParams {
            parent: self.form.hwnd,
            lang: self.lang,
            title0: &title,
            title1: &subtitle,
            choices: &entries,
            numsel: 1,
            checkboxes: 0,
            width: 400,
            height: 300,
            sort: true,
            single: 0,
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

    fn dispatch_prompt(&mut self, event: UiEvent) {
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        let hwnd = prompt.form.hwnd as isize;
        match event {
            UiEvent::Key { vk, .. } => match vk {
                0x0D => prompt.finish_ok(),
                0x1B => {
                    prompt.done = true;
                    prompt.accepted = false;
                }
                _ => {}
            },
            UiEvent::Close { window } if window == hwnd => {
                prompt.done = true;
                prompt.accepted = false;
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                if let Some(var) = prompt.form.var_by_control_id(id) {
                    if var == "$DUSERINPUT" && code == 0x0300 {
                        prompt.value = prompt.form.text("$DUSERINPUT");
                    } else if code == 0 {
                        // GETUSERVALUE (70586-70655) creates $_OK / $_NO.
                        match var {
                            "$_OK" => prompt.finish_ok(),
                            "$_NO" => {
                                prompt.done = true;
                                prompt.accepted = false;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        if prompt.done {
            let prompt = self.prompt.take().expect("prompt");
            let accepted = prompt.accepted;
            let value = prompt.value.clone();
            let action = self.prompt_action.take();
            self.form.enable(true);
            self.form.foreground();
            if accepted {
                self.finish_prompt(action, value);
            }
        }
    }

    fn finish_prompt(&mut self, action: Option<QuickAction>, value: String) {
        match action {
            Some(QuickAction::TriggerTarget(_)) => {}
            Some(QuickAction::DemandResidentsMax) => {
                self.finish_demand_residents_max(&value);
            }
            _ => {
                // $BTGETFRESHGUID (71746-71751): set INAME, then
                // UPDATEGUIDLABEL(GETFREEGUID($G_BASEGUID)).
                if value.is_empty() {
                    return;
                }
                if self.model.is_some() {
                    let Some(loaded) = self.loaded.as_ref() else {
                        return;
                    };
                    let new_guid = free_guid_with(loaded, self.allocator.as_ref());
                    if let Some(model) = self.model.as_mut() {
                        model.name = value.clone();
                        model.guid = new_guid.clone();
                        model.cloned = true;
                    }
                    self.form.set_text("$INAME", &value);
                    self.form.set_text("$IGUID", &new_guid);
                    self.form.set_bk_color_var("$IGUID", Some(15_843_084));
                    self.refresh_demand_panel();
                }
            }
        }
    }

    fn dispatch_quickload(&mut self, event: UiEvent) {
        let Some(quickload) = self.quickload.as_mut() else {
            return;
        };
        // A close request on the main window while the dialog is modal cancels
        // the dialog and then closes the app.
        let main_close = matches!(
            event,
            UiEvent::Close { window } if window == self.form.hwnd as isize
        );
        let finished = {
            let env = QuickLoadEnv {
                resources: &self.resources,
                loaded: self.loaded.as_ref(),
                texts: &self.texts,
            };
            quickload.handle_event(event, &env)
        };
        if finished || main_close {
            let quickload = self.quickload.take().expect("quickload");
            let accepted = quickload.accepted;
            let result = quickload.result.clone();
            let action = self.quick_action.take();
            drop(quickload);
            self.form.enable(true);
            self.form.foreground();
            if main_close {
                self.quit = true;
                return;
            }
            if accepted {
                if let Some(result) = result {
                    self.finish_quick_action(action, result.text);
                }
            }
        }
    }

    fn finish_quick_action(&mut self, action: Option<QuickAction>, text: String) {
        match action {
            Some(QuickAction::CloneObject) => {}
            Some(QuickAction::WarehouseImport) => {
                // UPDATEPRODUCTUSAGELIST(guid): take the other product's
                // warehouse usage lists.
                if let Some(loaded) = self.loaded.as_ref() {
                    if let Some(index) = loaded
                        .catalog
                        .assets
                        .iter()
                        .position(|asset| asset.guid == text)
                    {
                        let editor_files = self.resources.editor_files.clone();
                        if let Ok(other) = ProductModel::load(
                            loaded,
                            index,
                            editor_files.as_deref(),
                            &self.texts,
                            self.lang,
                        ) {
                            let rows = other.warehouse_rows;
                            if let Some(model) = self.model.as_mut() {
                                model.warehouse_rows = rows.clone();
                            }
                            self.form.listview_clear("$LPRODUCTLISTS");
                            for row in &rows {
                                self.form.listview_add_row(
                                    "$LPRODUCTLISTS",
                                    &[row.list.clone(), row.id.clone(), row.pos.clone()],
                                );
                            }
                            self.sync_warehouse_model_from_listview();
                            if !rows.is_empty() {
                                self.form.listview_select("$LPRODUCTLISTS", 0);
                            }
                        }
                    }
                }
            }
            Some(QuickAction::WarehouseAdd) => {
                // MODE=1 returns "name->guid"; SCOLONSTRINGTOLISTVIEW splits on
                // ';', replaces "->" with "|" and adds the row(s).
                let mut rows = Vec::new();
                for entry in text.split(';') {
                    let entry = entry.trim();
                    if entry.is_empty() {
                        continue;
                    }
                    let (name, guid) = entry
                        .split_once("->")
                        .map(|(name, guid)| (name.to_owned(), guid.to_owned()))
                        .unwrap_or_else(|| (entry.to_owned(), String::new()));
                    if !guid.is_empty() {
                        self.form.listview_add_row(
                            "$LPRODUCTLISTS",
                            &[name.clone(), guid.clone(), String::new()],
                        );
                        rows.push(crate::product::WarehouseRow {
                            list: name,
                            id: guid,
                            pos: String::new(),
                        });
                    }
                }
                let _ = rows;
                self.sync_warehouse_model_from_listview();
                let count = self.form.listview_count("$LPRODUCTLISTS");
                if count > 0 {
                    self.form.listview_select("$LPRODUCTLISTS", count - 1);
                }
            }
            Some(QuickAction::ExpeditionSlot(slot)) => {
                // SETEXPEDITION (49320-49332): button text = TEXTFORID(guid),
                // hidden GUID input = attribute name, amount = 1 for perks else 15.
                if slot >= 6 {
                    return;
                }
                let editor_files = self.resources.editor_files.clone();
                let attribute = expedition_attribute_for_guid(editor_files.as_deref(), &text)
                    .unwrap_or_else(|| text.clone());
                let label = if self.texts.contains(&text) {
                    self.texts.text_for_id(&text)
                } else {
                    format!("<<{attribute}>>")
                };
                let amount = if attribute.to_ascii_lowercase().contains("perk") {
                    "1"
                } else {
                    "15"
                };
                let n = slot + 1;
                self.form.set_text(&format!("$BTEXP{n}"), &label);
                self.form.set_text(&format!("$IEXPGUID{n}"), &attribute);
                self.form.set_text(&format!("$IEXP{n}"), amount);
                if let Some(model) = self.model.as_mut() {
                    model.expedition[slot] = crate::product::ExpeditionSlot {
                        attribute,
                        label,
                        amount: amount.to_owned(),
                    };
                }
            }
            Some(QuickAction::TriggerTarget(which)) => {
                self.apply_trigger_pick(which, &text);
            }
            Some(QuickAction::DemandConsumer) => {
                self.add_demand_consumers(&text);
            }
            Some(QuickAction::DemandResidentsMax) => {}
            None => {}
        }
    }

    /// `CHECKTRIGGERRADIO` population/object picker cases (52254-52325).
    fn apply_trigger_pick(&mut self, which: &str, guid: &str) {
        let Some(model) = self.model.as_mut() else {
            return;
        };
        let label = if self.texts.contains(guid) {
            self.texts.text_for_id(guid)
        } else {
            guid.to_owned()
        };
        let bind = model.trigger.bind;
        let (button, amount_var, guid_var) = match which {
            "unhide_population" => (
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
            ),
            "unlock_population" => (
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
            ),
            "unhide_object" => (
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
            ),
            "unlock_object" => (
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
            ),
            _ => return,
        };
        let target = match which {
            "unhide_population" => &mut model.trigger.unhide_population,
            "unlock_population" => &mut model.trigger.unlock_population,
            "unhide_object" => &mut model.trigger.unhide_object,
            "unlock_object" => &mut model.trigger.unlock_object,
            _ => return,
        };
        target.label = label.clone();
        target.guid = guid.to_owned();
        target.amount = "1".to_owned();
        self.form.set_text(button, &label);
        self.form.set_text(amount_var, "1");
        self.form.set_text(guid_var, guid);
        // Cross-assignment: same pair / bind mode (52260-52295).
        let other = match which {
            "unhide_population" => Some((
                "unlock_population",
                "$BTTRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATION",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
                "$ITRIGGERUNLOCKPOPULATIONGUID",
            )),
            "unlock_population" => Some((
                "unhide_population",
                "$BTTRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATION",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
                "$ITRIGGERUNHIDEPOPULATIONGUID",
            )),
            "unhide_object" => Some((
                "unlock_object",
                "$BTTRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECT",
                "$ITRIGGERUNLOCKOBJECTGUID",
                "$ITRIGGERUNLOCKOBJECTGUID",
            )),
            "unlock_object" => Some((
                "unhide_object",
                "$BTTRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECT",
                "$ITRIGGERUNHIDEOBJECTGUID",
                "$ITRIGGERUNHIDEOBJECTGUID",
            )),
            _ => None,
        };
        if let Some((other_name, other_button, other_amount, other_guid_input, _)) = other {
            let other_guid = match other_name {
                "unhide_population" => model.trigger.unhide_population.guid.clone(),
                "unlock_population" => model.trigger.unlock_population.guid.clone(),
                "unhide_object" => model.trigger.unhide_object.guid.clone(),
                _ => model.trigger.unlock_object.guid.clone(),
            };
            if bind || other_guid.is_empty() {
                match other_name {
                    "unhide_population" => {
                        model.trigger.unhide_population = TriggerTarget {
                            label: label.clone(),
                            amount: "1".to_owned(),
                            guid: guid.to_owned(),
                        };
                    }
                    "unlock_population" => {
                        model.trigger.unlock_population = TriggerTarget {
                            label: label.clone(),
                            amount: "1".to_owned(),
                            guid: guid.to_owned(),
                        };
                    }
                    "unhide_object" => {
                        model.trigger.unhide_object = TriggerTarget {
                            label: label.clone(),
                            amount: "1".to_owned(),
                            guid: guid.to_owned(),
                        };
                    }
                    _ => {
                        model.trigger.unlock_object = TriggerTarget {
                            label: label.clone(),
                            amount: "1".to_owned(),
                            guid: guid.to_owned(),
                        };
                    }
                }
                self.form.set_text(other_button, &label);
                self.form.set_text(other_amount, "1");
                self.form.set_text(other_guid_input, guid);
            }
        }
    }

    fn dispatch_main(&mut self, event: UiEvent) {
        match event {
            UiEvent::Wheel {
                window,
                steps,
                x,
                y,
            } if window == self.form.hwnd as isize => self.wheel(steps, x, y),
            UiEvent::Close { window } if window == self.form.hwnd as isize => {
                self.quit = true;
            }
            // Child dialogs (QuickLoad, GETUSERVALUE prompt) are destroyed
            // while the main loop keeps running; only the main window's
            // destruction ends the session.
            UiEvent::Destroyed { window } if window == self.form.hwnd as isize => {
                self.quit = true;
            }
            UiEvent::MenuCommand { window, id } if window == self.form.hwnd as isize => {
                self.handle_menu_command(id);
            }
            UiEvent::ContextMenu { window, target } if window == self.form.hwnd as isize => {
                if let Some(owner) = self.form.hwnd_by_var("$BTFINDERCUR") {
                    if target == owner as isize {
                        if let Some(command) = self.form.show_menu_at("$BTFINDERCUR", true) {
                            self.handle_menu_command(command);
                        }
                    }
                }
            }
            UiEvent::Command { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_command(id, code);
            }
            UiEvent::Notify { window, id, code } if window == self.form.hwnd as isize => {
                self.handle_notify(id, code);
            }
            UiEvent::Key { vk, ctrl, .. } => {
                self.handle_key(vk, ctrl);
            }
            _ => {}
        }
    }

    fn handle_notify(&mut self, id: u32, code: u32) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        if var == "$LPRODUCTLISTS" {
            // `$IDDBLCLK = 912` (71642): NM_CLICK or a selection change.
            if matches!(code as i32, -2 | -101) {
                self.select_warehouse_row();
            }
        }
        if var == "$PRODPOP_LRESIDENTSLIST" {
            // Single click (`$IDDBLCLK = 81811`, 71643–71654): select the row
            // and run REFRESHDEMANDVALUES. Double click (`$IDDBLCLK = 952`,
            // 71615–71625): prompt "Enter max. residents".
            let double_click = code == (-3i32 as u32);
            self.select_demand_row_from_list();
            if double_click {
                let current = self
                    .demand
                    .as_ref()
                    .and_then(|demand| {
                        demand
                            .selected_population()
                            .map(|guid| demand.residents_max(guid))
                    })
                    .unwrap_or(0);
                let message = translate(self.lang, "Enter max. residents");
                self.open_prompt(
                    &message,
                    &current.to_string(),
                    QuickAction::DemandResidentsMax,
                );
            }
        }
    }

    fn handle_key(&mut self, vk: u32, ctrl: bool) {
        // CHECKKEYBOARD 52123-52187.
        if !crate::settings_ui::shortcut_allowed(&self.resources, vk, ctrl) {
            return;
        }
        match vk {
            0x70 /* F1 */ => { /* Product editor: already active */ }
            0x71 /* F2 */ => self.request_editor(EditorKind::Farm),
            0x72 /* F3 */ => self.request_editor(EditorKind::Factory),
            0x73 /* F4 */ => self.request_editor(EditorKind::Item),
            0x74 /* F5 */ => self.request_editor(EditorKind::Vehicle),
            0x75 /* F6 */ => self.request_editor(EditorKind::Public),
            0x76 /* F7 */ => {} // TOGGLEMODELVIEWER: this editor has no viewer in the port yet
            0x77 /* F8 */ => self.open_xml_search_dialog(),
            0x78 /* F9 */ => self.open_import_dialog(),
            0x79 /* F10 */ => self.export_product(),
            0x4F /* O */ if ctrl => self.open_import_dialog(),
            0x53 /* S */ if ctrl => self.export_product(),
            _ => {}
        }
    }

    fn handle_command(&mut self, id: u32, code: u16) {
        let Some(var) = self.form.var_by_control_id(id) else {
            return;
        };
        // Edits, combos and lists.
        match var {
            "$INAME" | "$IDESC" | "$IPRICE" | "$IEXPBASEMORALE" | "$IEXP1" | "$IEXP2"
            | "$IEXP3" | "$IEXP4" | "$IEXP5" | "$IEXP6" => {
                if code == 0x0300 {
                    self.commit_var(var, false);
                }
                return;
            }
            "$ITRIGGERUNHIDEPOPULATION"
            | "$ITRIGGERUNLOCKPOPULATION"
            | "$ITRIGGERUNHIDEOBJECT"
            | "$ITRIGGERUNLOCKOBJECT" => {
                if code == 0x0300 {
                    let text = self.form.text(var);
                    self.commit_trigger_target(var, &text);
                }
                return;
            }
            "$PRODPOPVALUES[1]" | "$PRODPOPVALUES[2]" | "$PRODPOPVALUES[3]"
            | "$PRODPOPVALUES[4]" | "$PRODPOPVALUES[5]" | "$PRODPOPVALUES[6]"
            | "$PRODPOPVALUES[7]" | "$PRODPOPVALUES[8]" | "$PRODPOPVALUES[9]" => {
                if code == 0x0300 {
                    self.commit_demand_value(var);
                }
                return;
            }
            "$CBCATEGORYPRODUCT" | "$CBCIVLEVEL" => {
                if code == 1 {
                    self.commit_var(var, true);
                }
                return;
            }
            "$CMODERATE" | "$CCOLONY01" | "$CARCTIC" | "$CAFRICA" | "$CMODERATEPROD"
            | "$CCOLONY01PROD" | "$CARCTICPROD" | "$CAFRICAPROD" | "$CLOGRAIL" | "$CLOGSTREET"
            | "$CLOGSTRATEGIC" | "$CISABSTRACT" => {
                if code == 0 {
                    self.commit_var(var, false);
                    if var == "$CISABSTRACT" {
                        self.demand_set_current();
                        self.render_demand_values();
                    }
                }
                return;
            }
            "$CTRIGGERTRUE" | "$CTRIGGERPOPULATION" | "$CTRIGGEROBJECT" | "$CTRIGGERUNLOCK" => {
                if code == 0 {
                    if !self.form.is_checked(var) {
                        return;
                    }
                    let mode = match var {
                        "$CTRIGGERPOPULATION" => TriggerMode::Population,
                        "$CTRIGGEROBJECT" => TriggerMode::Objects,
                        "$CTRIGGERUNLOCK" => TriggerMode::Unlock,
                        _ => TriggerMode::Always,
                    };
                    if let Some(model) = self.model.as_mut() {
                        model.trigger.mode = mode;
                    }
                    self.apply_trigger_mode(mode);
                }
                return;
            }
            _ => {}
        }
        if code != 0 {
            return;
        }
        match var {
            "$DEFCANCEL" => {
                self.save_quick_state();
                self.quit = true;
            }
            "$BTMINIMIZE" => self.form.minimize(),
            "$BTGETFRESHGUID" => self.open_clone_prompt(),
            "$BTSWITCHLANG" => self.switch_language(),
            "$BTRELOAD" => self.reload_current(),
            "$BTHELP" => self.open_help("#producteditor"),
            "$BTHELPTRIGGER" => self.open_help("#trigger"),
            "$PRODPOP_BTHELP" => self.open_help("#demands"),
            "$BTDONATE" => self.open_about_dialog(),
            "$BTTRANS" => self.open_translator_dialog(),
            "$BTFINDER" => {
                if let Err(error) = open_external_xml_editor(self.form.hwnd, &self.resources) {
                    message_box(self.form.hwnd, &error, APP_TITLE, 0x40);
                }
            }
            "$BTFINDERCUR" => self.open_history_dialog(),
            "$DEFTOOLS" => {
                if let Some(command) = self.form.show_menu_at("$DEFTOOLS", false) {
                    self.handle_menu_command(command);
                }
            }
            "$DEFPRODUCT" => { /* current editor */ }
            "$DEFFARM" => self.request_editor(EditorKind::Farm),
            "$DEFFACTORY" => self.request_editor(EditorKind::Factory),
            "$DEFITEM" => self.request_editor(EditorKind::Item),
            "$DEFVEHICLE" => self.request_editor(EditorKind::Vehicle),
            "$DEFPUBLIC" => self.request_editor(EditorKind::Public),
            "$DEFDOCKLANDS" => self.request_editor(EditorKind::Docklands),
            "$DEFRESEARCH" => self.request_editor(EditorKind::Research),
            "$DEFXMLSEARCH" => self.open_xml_search_dialog(),
            "$DEFIMPORT" => self.open_import_dialog(),
            "$DEFEXPORT" => self.export_product(),
            "$BTICON" => self.open_icon_chooser_dialog(),
            "$BTOBJID" => self.pick_object_id_cache(),
            "$ISTORAGELEVEL" => self.open_choice(ChoiceAction::StorageLevel),
            "$BTFINDPRODUCER" => self.find_product_relations(true),
            "$BTFINDCONSUMER" => self.find_product_relations(false),
            "$DEFPOPULATION" => self.open_demand_preview(),
            "$PRODPOP_BTADDCONSUMER" => self.open_demand_consumer_picker(),
            "$PRODPOP_BTDELCONSUMER" => self.delete_demand_consumer(),
            "$PRODPOP_BTRESETCONSUMER" => self.reset_demand_consumer(),
            "$PRODPOP_BTRATEDOWN2" | "$PRODPOP_BTRATEDOWN1" | "$PRODPOP_BTRATEUP1"
            | "$PRODPOP_BTRATEUP2" => self.apply_demand_rate_button(var),
            "$BTEXP1" => self.open_expedition_picker(0),
            "$BTEXP2" => self.open_expedition_picker(1),
            "$BTEXP3" => self.open_expedition_picker(2),
            "$BTEXP4" => self.open_expedition_picker(3),
            "$BTEXP5" => self.open_expedition_picker(4),
            "$BTEXP6" => self.open_expedition_picker(5),
            "$BTTRIGGERBIND" => self.toggle_trigger_bind(),
            "$BTFINDTRIGGER" => self.find_triggers(),
            "$BTIMPORTTRIGGER" => self.import_trigger(),
            "$BTTRIGGERUNHIDEPOPULATION" => self.open_trigger_picker("unhide_population", "_lPopulation"),
            "$BTTRIGGERUNLOCKPOPULATION" => self.open_trigger_picker("unlock_population", "_lPopulation"),
            "$BTTRIGGERUNHIDEOBJECT" => self.open_trigger_picker(
                "unhide_object",
                "_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods",
            ),
            "$BTTRIGGERUNLOCKOBJECT" => self.open_trigger_picker(
                "unlock_object",
                "_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods",
            ),
            "$BTCONSUMER" => self.warehouse_show_list("_lListConsumer"),
            "$BTCONSTRUCTION" => self.warehouse_show_list("_lListConstruction"),
            "$BTRAW" => self.warehouse_show_list("_lListRaw"),
            "$BTINTERMEDIATE" => self.warehouse_show_list("_lListProcess"),
            "$BTAGRI" => self.warehouse_show_list("_lListAgricultural"),
            "$BTPRODUCTSOLDWORLD" => self.warehouse_show_list("_lListModerate"),
            "$BTPRODUCTSNEWWORLD" => self.warehouse_show_list("_lListColony01"),
            "$BTPRODUCTSARCTIC" => self.warehouse_show_list("_lListArctic"),
            "$BTPRODUCTSENBESA" => self.warehouse_show_list("_lListAfrica"),
            "$BTADDPRODUCTLIST" => self.open_warehouse_add(),
            "$BTIMPORTPRODUCTLIST" => self.open_warehouse_import(),
            "$BTREMOVEPRODUCTLIST" => self.warehouse_delete_selected(),
            "$BTCLEARPRODUCTLIST" => self.warehouse_clear(),
            other if other.starts_with("$MENUARR[") => {
                if let Some(slot) = other
                    .strip_prefix("$MENUARR[")
                    .and_then(|rest| rest.strip_suffix(']'))
                    .and_then(|slot| slot.parse().ok())
                {
                    self.click_warehouse_slot(slot);
                }
            }
            _ => {}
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
    /// this editor's quick files and load the Product record.
    fn load_search_result_guid(&mut self, guid: &str) {
        let guid = guid.trim();
        if guid.is_empty() {
            return;
        }
        if let Some(kind) = cross_editor_kind_for_guid(
            self.loaded.as_ref(),
            self.resources.editor_files.as_deref(),
            guid,
            EditorKind::Product,
        ) {
            let workspace = self.quick_workspace();
            if let Some(quick_kind) = quick_kind_for_editor(kind) {
                let _ = clear_quick_kind(&workspace, quick_kind);
            }
            request_load_guid(guid);
            self.request_editor(kind);
            return;
        }
        let workspace = self.quick_workspace();
        let _ = clear_quick_kind(&workspace, crate::quicksave::QuickSaveKind::Product);
        let index = self.loaded.as_ref().and_then(|loaded| {
            loaded
                .catalog
                .assets
                .iter()
                .position(|asset| asset.guid == guid)
        });
        match index {
            Some(index) => self.load_product_record(index, guid, false),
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

    /// `$BTOBJID` (PRODUCT_EDITOR 71689–71693): `QUICKCHOICE("ID",
    /// GT("Choose"), $ARRPRODUCTIDS, …)` over `res/cache/product_ids.cache`.
    fn pick_object_id_cache(&mut self) {
        let title1 = translate(self.lang, "Choose");
        let Some(value) = pick_id_cache(
            &mut self.picker_seam,
            self.form.hwnd,
            self.lang,
            &self.resources,
            &self.texts,
            "ID",
            &title1,
            "product_ids.cache",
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

    /// `$BTFINDPRODUCER` / `$BTFINDCONSUMER` → `SHOWPRODUCER` / `SHOWCOSUMENTS`
    /// (43780–43807): query the loaded catalog (`catalog_query::show_producer`
    /// / `show_consumers`), offer the matches in the native picker and load the
    /// chosen asset through `LOADOBJECT` (`load_search_result_guid`).
    fn find_product_relations(&mut self, producer: bool) {
        let Some(guid) = self.model.as_ref().map(|model| model.guid.clone()) else {
            return;
        };
        let guids = {
            let Some(loaded) = self.loaded.as_ref() else {
                message_box(
                    self.form.hwnd,
                    "Load an assets.xml first (the producer/consumer query needs the catalog).",
                    APP_TITLE,
                    0x30,
                );
                return;
            };
            let is_abstract = self.model.as_ref().is_some_and(|model| model.abstract_good);
            if producer {
                crate::catalog_query::show_producer(loaded, &guid, is_abstract)
            } else {
                crate::catalog_query::show_consumers(loaded, &guid)
            }
        };
        let title1 = translate(self.lang, "Choose");
        let Some(chosen) = pick_guids(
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

    /// Tools menu/button `$BTTRANS`: native `GUITRANSLATOR` (F56, 74582–74710).
    /// `local/trans_<suffix>.xml` is created under the writable
    /// `<settings-app-root>/translator` sandbox; the shipped `res/trans_ger.xml`
    /// seed is only read. On changes the game-text dictionary reloads
    /// (`SETLANG($G_LANG)` equivalent).
    fn open_translator_dialog(&mut self) {
        let app_dir = self.tool_sandbox_root().join("translator");
        let options = crate::translator_ui::TranslatorOptions::new(&app_dir);
        match crate::translator_ui::gui_translator(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &options,
        ) {
            Ok(outcome) => {
                if outcome.changed {
                    self.texts = self.resources.load_texts(self.lang).unwrap_or_default();
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the translation editor: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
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

    /// Writable `DemandLayout` for the `$PRODPOP*` editor: the sandbox
    /// `<settings-app-root>/product-demand` gets a copy of the shipped
    /// `EditorFiles/Population` inputs once (`Temp/Population` is the working
    /// copy created by `REFRESHDEMAND`).
    fn demand_layout(&self) -> crate::demand_ui::DemandLayout {
        let root = self.tool_sandbox_root().join("product-demand");
        if let Some(shipped) = self.resources.editor_files.as_ref() {
            let _ = copy_sandbox_tree(
                &shipped.join("Population"),
                &root.join("EditorFiles").join("Population"),
            );
        }
        crate::demand_ui::DemandLayout::new(root)
    }

    /// `LOADPRODUCTXML` → `REFRESHDEMAND(0)` (50421) + `REFRESHDEMANDVALUES`
    /// (50199–50270): rebuild the demand editor for the current model.
    fn refresh_demand_panel(&mut self) {
        let Some(model) = self.model.as_ref() else {
            self.demand = None;
            return;
        };
        let guid = model.guid.clone();
        let is_abstract = model.abstract_good;
        let layout = self.demand_layout();
        let mut demand = crate::product_demand::PopulationDemandEditor::new(layout);
        demand.reload_texts(&self.resources, self.lang);
        demand.set_product_guid(&guid);
        demand.set_abstract(is_abstract);
        self.demand = Some(demand);
        self.reload_demand_rows();
    }

    /// Sync `$IGUID` / `$CISABSTRACT` into the demand editor state.
    fn demand_set_current(&mut self) {
        let Some(model) = self.model.as_ref() else {
            return;
        };
        let guid = model.guid.clone();
        let is_abstract = model.abstract_good;
        if let Some(demand) = self.demand.as_mut() {
            demand.set_product_guid(&guid);
            demand.set_abstract(is_abstract);
        }
    }

    fn render_demand_rows(&self, rows: &[crate::product_demand::DemandRow]) {
        let form = &self.form;
        form.listview_clear("$PRODPOP_LRESIDENTSLIST");
        form.listview_clear_row_colors("$PRODPOP_LRESIDENTSLIST");
        for (index, row) in rows.iter().enumerate() {
            let cells: Vec<String> = row.cells().iter().map(|cell| (*cell).to_owned()).collect();
            form.listview_add_row("$PRODPOP_LRESIDENTSLIST", &cells);
            if let Some(colour) = row.colour {
                form.listview_set_row_color("$PRODPOP_LRESIDENTSLIST", index, colour as u32);
            }
        }
    }

    /// `REFRESHDEMAND(0)` (50327–50369): rebuild `$PRODPOP_LRESIDENTSLIST`,
    /// select the first row and run `REFRESHDEMANDVALUES`.
    fn reload_demand_rows(&mut self) {
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.refresh_demand()
        };
        match result {
            Ok(report) => {
                self.render_demand_rows(&report.rows);
                for (column, width) in report.column_widths.iter().enumerate() {
                    self.form
                        .listview_set_column_width("$PRODPOP_LRESIDENTSLIST", column, *width);
                }
                let selected = self
                    .demand
                    .as_ref()
                    .and_then(|demand| demand.selected_population())
                    .and_then(|guid| {
                        report
                            .rows
                            .iter()
                            .position(|row| row.population_guid == guid)
                    });
                if let Some(index) = selected {
                    self.form.listview_select("$PRODPOP_LRESIDENTSLIST", index);
                }
            }
            Err(_) => {
                self.render_demand_rows(&[]);
            }
        }
        self.render_demand_values();
    }

    /// `REFRESHDEMANDVALUES()` (50199–50270): caption, inputs, enable state
    /// and button images for the selected population.
    fn render_demand_values(&mut self) {
        let view = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            match demand.refresh_demand_values() {
                Ok(view) => view,
                Err(_) => return,
            }
        };
        let form = &self.form;
        form.set_text("$PRODPOPLABELS[0]", &view.category.label(self.lang));
        for index in 1..=9usize {
            form.set_text(&format!("$PRODPOPVALUES[{index}]"), view.values.get(index));
            form.set_enabled_var(
                &format!("$PRODPOPLABELS[{index}]"),
                view.controls.inputs_enabled,
            );
            form.set_enabled_var(
                &format!("$PRODPOPVALUES[{index}]"),
                if index == 1 {
                    view.controls.amount_enabled
                } else {
                    view.controls.inputs_enabled
                },
            );
        }
        form.set_image(
            "$PRODPOP_BTRATEDOWN1",
            &self.resources,
            view.controls.rate_down1_image,
        );
        form.set_image(
            "$PRODPOP_BTRATEDOWN2",
            &self.resources,
            view.controls.rate_down2_image,
        );
        form.set_image(
            "$PRODPOP_BTRATEUP1",
            &self.resources,
            view.controls.rate_up1_image,
        );
        form.set_image(
            "$PRODPOP_BTRATEUP2",
            &self.resources,
            view.controls.rate_up2_image,
        );
        form.set_image(
            "$PRODPOP_BTDELCONSUMER",
            &self.resources,
            view.controls.delete_image,
        );
    }

    /// `SAVEDEMANDVALUES(0)` (50093–50155) + `UPDATEDEMANDPREVIEW` (50149).
    fn save_demand_values(&mut self, refresh_rows: bool) {
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.save_demand_values().map(|report| {
                let colour = demand.amount_colour();
                (report, colour)
            })
        };
        let Ok((report, colour)) = result else {
            return;
        };
        let form = &self.form;
        form.set_text("$PRODPOPLABELS[0]", &report.category.label(self.lang));
        form.set_bk_color_var("$PRODPOPVALUES[1]", Some(colour as u32));
        if refresh_rows {
            self.render_demand_rows(&report.rows);
        }
        self.update_demand_preview();
    }

    /// `UPDATEDEMANDPREVIEW($SELID)` (74938–74998) on the open panel, if any.
    fn update_demand_preview(&mut self) {
        let update = {
            let (Some(demand), Some(panel)) = (self.demand.as_ref(), self.demand_preview.as_mut())
            else {
                return;
            };
            demand.update_preview(panel)
        };
        if let Err(error) = update {
            eprintln!("warning: demand preview update failed: {error}");
        }
    }

    /// `$DEFPOPULATION` (71704–71710): `CREATEDEMANDPREVIEW` → if a row is
    /// selected `UPDATEDEMANDPREVIEW($SELID)` → `@SW_SHOW`.
    fn open_demand_preview(&mut self) {
        if self.demand_preview.is_some() {
            self.update_demand_preview();
            return;
        }
        let opened = {
            let Some(demand) = self.demand.as_ref() else {
                return;
            };
            demand.open_preview(self.form.hwnd, self.lang, &self.resources)
        };
        match opened {
            Ok(panel) => self.demand_preview = Some(panel),
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open the demand preview: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    /// `ADDCONSUMER` `QUICKLOAD("", "_lPopulation", 1, 0, ..., 1, 1)` (50157).
    fn open_demand_consumer_picker(&mut self) {
        if self.model.is_none() || self.demand.is_none() {
            return;
        }
        self.open_quickload("_lPopulation", 1, 0, QuickAction::DemandConsumer);
    }

    fn add_demand_consumers(&mut self, selection: &str) {
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.add_consumer_selection(selection)
        };
        match result {
            Ok(report) => {
                if !report.added.is_empty() {
                    self.reload_demand_rows();
                    self.update_demand_preview();
                }
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// `DELCONSUMER` (50175–50194, 71676–71678).
    fn delete_demand_consumer(&mut self) {
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.delete_consumer()
        };
        match result {
            Ok(report) => {
                self.render_demand_rows(&report.rows);
                if let Some(index) = report.selected_index {
                    if index < report.rows.len() {
                        self.form.listview_select("$PRODPOP_LRESIDENTSLIST", index);
                    }
                }
                self.render_demand_values();
                self.update_demand_preview();
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// `RESETPOPULATION` + `REFRESHDEMAND(0)` + `REFRESHDEMANDVALUES`
    /// (50195–50198, 71679–71688).
    fn reset_demand_consumer(&mut self) {
        let population = self
            .demand
            .as_ref()
            .and_then(|demand| demand.selected_population().map(str::to_owned));
        let Some(population) = population else {
            return;
        };
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.reset_population(&population)
        };
        match result {
            Ok(_report) => {
                self.reload_demand_rows();
                self.update_demand_preview();
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// Rate buttons (71564–71603): adjust the amount, show it in
    /// `$PRODPOPVALUES[1]` and run `SAVEDEMANDVALUES(0)`.
    fn apply_demand_rate_button(&mut self, var: &str) {
        let shift = unsafe {
            (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT as i32,
            ) as i16)
                < 0
        };
        let amount = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.apply_rate_button(var, shift)
        };
        let Some(amount) = amount else {
            return;
        };
        self.form.set_text("$PRODPOPVALUES[1]", &amount);
        self.save_demand_values(true);
    }

    fn commit_demand_value(&mut self, var: &str) {
        let Some(index) = var
            .strip_prefix("$PRODPOPVALUES[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|index| index.parse::<usize>().ok())
        else {
            return;
        };
        if !(1..=9).contains(&index) {
            return;
        }
        let value = self.form.text(var);
        if let Some(demand) = self.demand.as_mut() {
            demand.set_value(index, value);
        }
        self.save_demand_values(true);
    }

    fn select_demand_row_from_list(&mut self) {
        let Some(row) = self.form.listview_selected("$PRODPOP_LRESIDENTSLIST") else {
            return;
        };
        let guid = self.form.listview_cell("$PRODPOP_LRESIDENTSLIST", row, 1);
        if guid.is_empty() {
            return;
        }
        let selected = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.select_population(&guid)
        };
        if selected {
            self.render_demand_values();
        }
    }

    fn finish_demand_residents_max(&mut self, value: &str) {
        if value.trim().is_empty() {
            return;
        }
        let result = {
            let Some(demand) = self.demand.as_mut() else {
                return;
            };
            demand.set_selected_residents_max(value)
        };
        match result {
            Ok(_) => {
                self.reload_demand_rows();
                self.update_demand_preview();
            }
            Err(error) => {
                message_box(self.form.hwnd, &error, APP_TITLE, 0x30);
            }
        }
    }

    /// `$M_HIST_DEL` / `$M_HIST_SHOW` (58571–58606) and `$BTFINDERCUR`
    /// (58590–58595): native history panel (`open_history`, F28) over this
    /// editor's persistent `$G_HISTORY` stack (every loaded GUID is recorded
    /// via `History::add`; delete/clear/load mutations are kept from
    /// `HistoryResult::history`). The workspace directory is the writable
    /// sandbox `<settings_app_root>/history/Workspace`. A confirmed row loads
    /// the GUID through `load_search_result_guid` (`LOADOBJECT`, 58474–58479).
    /// Deviation: `open_history` is modal (Close hides it), whereas the
    /// AutoIt panel toggles as a non-modal side window.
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
            _ => {}
        }
    }

    // -----------------------------------------------------------------
    // Actions
    // -----------------------------------------------------------------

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
        quick_workspace(&self.resources, self.quick_root_override.as_deref())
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
    /// `Temp/products.quick` (+ ListView sidecars).
    fn save_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        let icon = self.current_icon.clone().unwrap_or_default();
        if let Err(error) = save_form_quick_compat(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Product,
            icon,
        ) {
            eprintln!("warning: DEFSAVE failed: {error}");
        }
    }

    /// `DEFLOAD()` (72073–72089) into the freshly loaded Product form.
    fn load_quick_state(&mut self) {
        if !self.quick_wiring_enabled() {
            return;
        }
        let workspace = self.quick_workspace();
        match load_startup_quick(
            &self.form,
            &workspace,
            crate::quicksave::QuickSaveKind::Product,
        ) {
            Ok(Some(report)) => {
                if let Some(icon) = report.current_icon.filter(|icon| !icon.trim().is_empty()) {
                    self.current_icon = Some(icon);
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("warning: DEFLOAD failed: {error}"),
        }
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

    fn open_clone_prompt(&mut self) {
        let default = self
            .model
            .as_ref()
            .map(|model| model.name.clone())
            .unwrap_or_default();
        self.open_prompt("New object:", &default, QuickAction::CloneObject);
    }

    fn open_prompt(&mut self, message: &str, default: &str, action: QuickAction) {
        match build_prompt(&self.resources, self.lang, self.form.hwnd, message, default) {
            Ok(prompt) => {
                self.form.enable(false);
                self.prompt = Some(prompt);
                self.prompt_action = Some(action);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not open input dialog: {error}"),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn open_quickload(&mut self, filter: &str, tag: i32, mode: i32, action: QuickAction) {
        match QuickLoad::open(
            self.form.hwnd,
            self.lang,
            filter,
            tag,
            mode,
            "",
            &self.resources,
            self.resources.editor_files.as_deref(),
            self.loaded.as_ref(),
            &self.texts,
        ) {
            Ok(quickload) => {
                self.form.enable(false);
                self.quickload = Some(quickload);
                self.quick_action = Some(action);
            }
            Err(error) => self.not_ported(&format!("Import dialog (QUICKLOAD: {error})")),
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

    fn open_import_dialog(&mut self) {
        self.import_object();
    }

    fn open_expedition_picker(&mut self, slot: usize) {
        // SETEXPEDITION (49320-49332): QUICKLOAD("", "#_lExpedition", 0, 0, $PARENT).
        self.open_quickload("#_lExpedition", 0, 0, QuickAction::ExpeditionSlot(slot));
    }

    fn open_trigger_picker(&mut self, which: &'static str, filter: &str) {
        // Trigger picker calls use TAG 0/1, MODE 0.
        self.open_quickload(filter, 0, 0, QuickAction::TriggerTarget(which));
    }

    fn open_warehouse_add(&mut self) {
        if self.model.is_none() {
            return;
        }
        // 71729-71733: QUICKLOAD("Choose", "_lListModerate;_lListColony01;_lListArctic;_lListAfrica", -1, 1, $PRODUCTGUI).
        self.open_quickload(
            "_lListModerate;_lListColony01;_lListArctic;_lListAfrica",
            -1,
            1,
            QuickAction::WarehouseAdd,
        );
    }

    fn open_warehouse_import(&mut self) {
        if self.model.is_none() {
            return;
        }
        // 71724-71727: QUICKLOAD("Load asset", "#_pProducts", 1, 0, $PRODUCTGUI).
        self.open_quickload("#_pProducts", 1, 0, QuickAction::WarehouseImport);
    }

    fn warehouse_show_list(&mut self, filter: &str) {
        // QREFRESHLIST($LPRODUCTLISTS, "_lListConsumer") etc. (71715-71742).
        let mut rows: Vec<crate::product::WarehouseRow> = Vec::new();
        if let Some(editor_files) = &self.resources.editor_files {
            let list_file = editor_files.join(filter).join("xml.list");
            if let Ok(contents) = fs::read_to_string(&list_file) {
                for line in contents.lines() {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let Some((guid, fallback)) = crate::product::parse_list_file_name(line) else {
                        continue;
                    };
                    let label = if self.texts.contains(&guid) {
                        self.texts.text_for_id(&guid)
                    } else {
                        fallback
                    };
                    rows.push(crate::product::WarehouseRow {
                        list: label,
                        id: guid,
                        pos: String::new(),
                    });
                }
            }
        }
        self.form.listview_clear("$LPRODUCTLISTS");
        for row in &rows {
            self.form.listview_add_row(
                "$LPRODUCTLISTS",
                &[row.list.clone(), row.id.clone(), row.pos.clone()],
            );
        }
        let _ = rows;
        self.sync_warehouse_model_from_listview();
        if self.form.listview_count("$LPRODUCTLISTS") > 0 {
            self.form.listview_select("$LPRODUCTLISTS", 0);
        }
    }

    /// Rebuild the model's warehouse rows from the live ListView, preserving
    /// the original `LVS_SORTASCENDING` display order and any edited Pos cells.
    fn sync_warehouse_model_from_listview(&mut self) {
        let count = self.form.listview_count("$LPRODUCTLISTS");
        let mut rows = Vec::with_capacity(count);
        for index in 0..count {
            let cells = self.form.listview_cells("$LPRODUCTLISTS", index, 3);
            rows.push(crate::product::WarehouseRow {
                list: cells.first().cloned().unwrap_or_default(),
                id: cells.get(1).cloned().unwrap_or_default(),
                pos: cells.get(2).cloned().unwrap_or_default(),
            });
        }
        if let Some(model) = self.model.as_mut() {
            model.warehouse_rows = rows;
        }
    }

    fn warehouse_delete_selected(&mut self) {
        // _GUICtrlListView_DeleteItemsSelected($LPRODUCTLISTS).
        let Some(index) = self.form.listview_selected("$LPRODUCTLISTS") else {
            return;
        };
        self.form.listview_delete_selected("$LPRODUCTLISTS");
        self.sync_warehouse_model_from_listview();
        let count = self.form.listview_count("$LPRODUCTLISTS");
        if count > 0 {
            self.form
                .listview_select("$LPRODUCTLISTS", index.min(count - 1));
        }
    }

    fn warehouse_clear(&mut self) {
        self.form.listview_clear("$LPRODUCTLISTS");
        self.sync_warehouse_model_from_listview();
    }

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
        let mode = converted.mode;
        if let Some(model) = self.model.as_mut() {
            model.trigger = converted.clone();
        }
        self.apply_trigger_mode(mode);
        self.sync_trigger_values(&converted);
    }

    fn trigger_source(&self) -> crate::trigger_output::EditorTriggerSource {
        crate::trigger_output::EditorTriggerSource::Product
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

    fn reload_current(&mut self) {
        // BTRELOAD (72197-72201): drop cached quick files first.
        clear_quick_sandbox(&self.resources);
        // Rebuild the Product editor from the source
        // asset; unsaved model edits are discarded.
        let Some(guid) = self.model.as_ref().map(|model| model.guid.clone()) else {
            return;
        };
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        if let Some(index) = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == guid)
        {
            self.load_product_record(index, &guid, false);
        }
    }

    fn switch_language(&mut self) {
        // The help panel holds translated chrome/content; close it so the
        // next `INFOBOX` reopens it in the new language (source SETLANG).
        if let Some(panel) = self.help_panel.take() {
            panel.close();
        }
        // GUISWITCHLANG: the original recreates the GUI in the other language
        // after DEFSAVE. Edits are preserved in the in-memory model and
        // re-applied after the form is rebuilt.
        let new_lang = match self.lang {
            Lang::English => Lang::German,
            Lang::German => Lang::English,
        };
        let new_texts = self.resources.load_texts(new_lang).unwrap_or_default();
        let new_form = match create_product_form(
            &self.resources,
            new_lang,
            self.opts.manual_guid,
            self.opts.x,
            self.opts.y,
        ) {
            Ok(form) => form,
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Language switch failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return;
            }
        };
        let old = std::mem::replace(&mut self.form, new_form);
        self.lang = new_lang;
        self.texts = new_texts;
        drop(old);
        self.form.show();
        self.initialise_product_controls();
        let Some(snapshot) = self.model.clone() else {
            return;
        };
        let Some(loaded) = self.loaded.as_ref() else {
            return;
        };
        // Re-resolve localized texts for the new language without discarding
        // the user's unsaved edits: load a fresh model from the DOM, then
        // overlay the editable fields of the snapshot.
        let overlay = snapshot.clone();
        let guid = snapshot.guid.clone();
        let Some(index) = loaded
            .catalog
            .assets
            .iter()
            .position(|asset| asset.guid == guid)
        else {
            return;
        };
        if let Some(model) = self.model.as_mut() {
            // Keep the old model until load_product_record replaces it.
            let _ = model;
        }
        self.load_product_record(index, &guid, true);
        if let Some(model) = self.model.as_mut() {
            model.name = overlay.name;
            model.description = overlay.description;
            model.price = overlay.price;
            model.category_guid = overlay.category_guid;
            model.civ_level = overlay.civ_level;
            model.storage_level = overlay.storage_level;
            model.regions = overlay.regions;
            model.production_regions = overlay.production_regions;
            model.rail = overlay.rail;
            model.street = overlay.street;
            model.strategic = overlay.strategic;
            model.abstract_good = overlay.abstract_good;
            model.morale = overlay.morale;
            model.expedition = overlay.expedition;
            model.object_id = overlay.object_id;
            model.trigger = overlay.trigger;
            model.cloned = overlay.cloned;
            model.guid = overlay.guid;
            model.warehouse_rows = overlay.warehouse_rows;
        }
        self.sync_form_from_model();
        self.refresh_demand_panel();
    }

    /// Export the edited product (`SAVEPRODUCT` 55985–56218 → `CREATEMOD`
    /// 53064–53283).
    ///
    /// Builds the legacy `<ModOps>` XML (field writes, Replace vs
    /// addNextSibling anchor 114341, triggers 56041, `SAVEDEMANDDATA` 56176,
    /// `SAVEMODTOOLDATA` 56199), then opens the native F14 `MOD exportieren` /
    /// `Export MOD` dialog (`createmod_ui::open_create_mod`) with a
    /// `CreateModRequest` carrying the current name, GUIDs, region, icon and
    /// `<ModTool>` data. The dialog derives the final folder name (including
    /// the `_aw` region suffix, 53169–53174), asks `Mod exists. Overwrite?`
    /// about that final name, runs `MODGETGUID` → `MODDELETE` wrapper cleanup
    /// and writes the complete mod folder under `<settings-app-root>/new_mods`
    /// (11 texts, `modtool.tag`, icon, optional install to the game `mods`
    /// folder).
    ///
    /// **Legacy overwrite defect fixed:** AutoIt `SAVEPRODUCT` called
    /// `ASKOVERWRITE($MODNAME)` at 56187 with the unsuffixed cleaned object
    /// name, before `CREATEMOD` appended the region suffix; the F14 dialog's
    /// own `plan_export`/`derive_export_names` path now checks the final
    /// `_aw` folder (and `createmod_ui` performs the MODGETGUID/MODDELETE
    /// cleanup at 61282–61286 / 44687–44723).
    ///
    /// `--auto-save` remains the evidence-only raw XML file output.
    fn export_product(&mut self) {
        let Some(bundle) = self.prepare_product_export() else {
            return;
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
            self.write_product_xml_file(&path, &bundle);
            return;
        }
        if let Some(result) = crate::createmod_ui::open_create_mod(
            self.form.hwnd,
            self.lang,
            &self.resources,
            &request,
        ) {
            remember_auto_install_models(result.auto_install_models);
        }
    }

    /// F14 `CREATEMOD` request built from the current Product model (also the
    /// test seam verifying name, GUIDs, XML, icon and `_aw` suffix without
    /// opening the modal dialog).
    #[doc(hidden)]
    pub fn build_create_mod_request(
        &mut self,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let bundle = self
            .prepare_product_export()
            .ok_or_else(|| "no product loaded".to_owned())?;
        let request = self.create_mod_request_from_bundle(&bundle)?;
        self.last_create_request = Some(request.clone());
        Ok(request)
    }

    /// Request of the last export attempt (test/evidence seam).
    #[doc(hidden)]
    pub fn test_last_create_request(&self) -> Option<&crate::createmod_ui::CreateModRequest> {
        self.last_create_request.as_ref()
    }

    /// `SAVEPRODUCT` 56011–56015: a changed description gets its own text GUID,
    /// so the shared text of the source product is never overwritten.
    fn allocate_changed_description_guid(&mut self) {
        let (Some(loaded), Some(model)) = (self.loaded.as_ref(), self.model.as_mut()) else {
            return;
        };
        if model.description == model.baseline_description {
            return;
        }
        let guid = match &self.exported_description {
            // Same new text as the last export, or an edit of it: keep the GUID.
            Some((guid, _)) if *guid == model.description_guid => guid.clone(),
            _ => {
                let used: Vec<u32> = model.guid.parse().into_iter().collect();
                free_text_guid(loaded, self.allocator.as_ref(), &used)
            }
        };
        model.description_guid = guid.clone();
        self.exported_description = Some((guid.clone(), model.description.clone()));
        self.form.set_text("$IGUID_D", &guid);
    }

    /// `SAVEPRODUCT` 55985–56199 XML assembly (no file written).
    fn prepare_product_export(&mut self) -> Option<ProductExportBundle> {
        // 71753: SAVEDEMANDVALUES(0) before SAVEPRODUCT.
        self.demand_set_current();
        self.save_demand_values(true);
        self.allocate_changed_description_guid();
        let model = self.model.clone()?;
        // SAVEPRODUCT 56062: the asset points at the icon CREATEMOD copies. When
        // no icon file is available the loaded path is kept (it is still valid).
        let exported_icon = self
            .current_icon_path()
            .filter(|path| Path::new(path).is_file())
            .map(|_| modtool_features::export::product_icon_filename(&model.name));
        let loaded = self.loaded.as_mut()?;
        let mut notes: Vec<String> = Vec::new();
        // Apply all fields to the working DOM (SAVEPRODUCT field writes).
        for field in [
            ProductField::Guid,
            ProductField::Name,
            ProductField::Price,
            ProductField::Category,
            ProductField::CivLevel,
            ProductField::StorageLevel,
            ProductField::Regions,
            ProductField::ProductionRegions,
            ProductField::Rail,
            ProductField::Street,
            ProductField::Strategic,
            ProductField::Abstract,
            ProductField::Morale,
            ProductField::Expedition,
        ] {
            if let Err(error) = model.write_field(&mut loaded.document, field) {
                notes.push(format!("field {field:?} not written: {error}"));
            }
        }
        // The description text itself goes to `texts_*.xml`; the asset only
        // stores its GUID (56063).
        if let Err(error) =
            model.write_export_references(&mut loaded.document, exported_icon.as_deref())
        {
            notes.push(format!("icon/description reference not written: {error}"));
        }
        let asset_xml =
            match modtool_anno::splitter::serialize_asset_xml(&loaded.document, model.node) {
                Ok(xml) => xml,
                Err(error) => {
                    message_box(
                        self.form.hwnd,
                        &format!("Export failed while serializing the asset: {error}"),
                        APP_TITLE,
                        0x30,
                    );
                    return None;
                }
            };
        let mod_guid = model.guid.parse::<u64>().unwrap_or(0);
        let is_new = mod_guid >= MOD_GUID_BASE;
        let mut output = String::new();
        output.push_str("<?xml version=\"1.0\"?>\n");
        output.push_str(&format!("<!-- Author: {DEFAULT_AUTHOR} -->\n"));
        output.push_str("<ModOps>\n");
        if is_new {
            output.push_str("<ModOp GUID='114341' Type=\"addNextSibling\">\n");
        } else {
            output.push_str(&format!(
                "<ModOp GUID='{}' Type=\"Replace\" Path=\"/\">\n",
                model.guid
            ));
        }
        output.push_str(&asset_xml);
        output.push_str("\n</ModOp>\n</ModOps>\n");
        // 56041: OUTPUTTRIGGERS($OUTFILE, $GUID, "") for mod-range GUIDs.
        match append_export_triggers(
            &output,
            &model.guid,
            &[model.description_guid.as_str()],
            &model.trigger,
            &self.texts,
            self.loaded.as_ref(),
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
        // 56129–56175: warehouse lists and the global storage list.
        match product_list_modops(&model.guid, &model.warehouse_rows) {
            Ok(fragment) => {
                if let Some(close) = output.rfind("</ModOps>") {
                    output.insert_str(close, &fragment);
                }
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Export failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return None;
            }
        }
        // 71753 → SAVEPRODUCT 56176 → SAVEDEMANDDATA($FNAME1, ""): the
        // population demand ModOps follow the trigger fragments (56238–56309).
        match product_demand_fragment(self.demand.as_ref()) {
            Ok(fragment) => {
                if !fragment.is_empty() {
                    if let Some(close) = output.rfind("</ModOps>") {
                        output.insert_str(close, &fragment);
                    }
                }
            }
            Err(error) => notes.push(format!("demand data not written: {error}")),
        }
        // 56199: SAVEMODTOOLDATA($OUTFILE, ""): insert the <ModTool> block.
        let author = modtool_author(&self.resources);
        let modtool_data = modtool_features::export::ModToolData {
            product_lists: model
                .warehouse_rows
                .iter()
                .map(|row| (row.id.clone(), row.pos.clone()))
                .collect(),
            regions: Some(modtool_features::export::region_string(
                model.regions[0],
                model.regions[1],
                model.regions[2],
                model.regions[3],
            )),
            ..base_modtool_data(&author, trigger_output_state_from_ui(&model.trigger))
        };
        apply_export_modtool_block(
            &mut output,
            modtool_mods::compiler::LegacyEditor::Product,
            &modtool_data,
            &author,
            &mut notes,
        );
        // Self-check the generated ModOps XML before writing it.
        match crate::packaging::validate_export_modops(&output) {
            Ok(lint_notes) => notes.extend(lint_notes),
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Export failed: {error}"),
                    APP_TITLE,
                    0x30,
                );
                return None;
            }
        }
        Some(ProductExportBundle {
            model,
            output,
            modtool_data,
            author,
            notes,
            is_new,
        })
    }

    /// Evidence helper (`--auto-save`): write only the ModOps XML file.
    fn write_product_xml_file(&mut self, path: &Path, bundle: &ProductExportBundle) {
        match fs::write(path, bundle.output.as_bytes()) {
            Ok(()) => {
                let mut message = format!("Saved ModOps XML:\n{}\n", path.display());
                if bundle.is_new {
                    message.push_str("\nMod-range GUID: written with Type=\"addNextSibling\" (anchor 114341) like SAVEPRODUCT.\n");
                }
                if !bundle.notes.is_empty() {
                    message.push_str("\nNot written:\n");
                    for note in &bundle.notes {
                        message.push_str(&format!("- {note}\n"));
                    }
                }
                message.push_str(
                    "\n--auto-save wrote only the ModOps XML; an interactive export packages the mod folder.\n",
                );
                message_box(self.form.hwnd, &message, APP_TITLE, 0x40);
            }
            Err(error) => {
                message_box(
                    self.form.hwnd,
                    &format!("Could not write {}: {error}", path.display()),
                    APP_TITLE,
                    0x30,
                );
            }
        }
    }

    fn create_mod_request_from_bundle(
        &self,
        bundle: &ProductExportBundle,
    ) -> Result<crate::createmod_ui::CreateModRequest, String> {
        let app_root = export_app_root(&self.resources, self.export_root_override.as_deref());
        ensure_export_resources(&self.resources, &app_root)?;
        let model = &bundle.model;
        let region = modtool_features::export::region_string(
            model.regions[0],
            model.regions[1],
            model.regions[2],
            model.regions[3],
        );
        let layout = export_layout(&app_root, &bundle.author);
        let mut export = modtool_features::export::ExportRequest::new(
            layout,
            modtool_mods::compiler::LegacyEditor::Product,
            model.name.clone(),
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
        apply_create_mod_install_defaults(&mut request, &self.resources, &app_root);
        Ok(request)
    }

    // -----------------------------------------------------------------
    // Native inspection report (evidence for `--dump-report`)
    // -----------------------------------------------------------------

    fn write_report(&mut self) {
        if self.report_written {
            return;
        }
        self.report_written = true;
        let Some(path) = self.opts.dump_report.clone() else {
            return;
        };
        let mut out = String::new();
        out.push_str("ModTool native Win32 GUI inspection report\n");
        out.push_str("runtime: Rust + windows-sys (Win32 FFI), no AutoIt/.NET/egui\n");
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
        unsafe {
            let mut rect = windows_sys::Win32::Foundation::RECT::default();
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(self.form.hwnd, &mut rect);
            let mut client = windows_sys::Win32::Foundation::RECT::default();
            windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(self.form.hwnd, &mut client);
            out.push_str(&format!(
                "window_rect: ({}, {}, {}, {})\n",
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top
            ));
            out.push_str(&format!(
                "client_size: {}x{}\n",
                client.right - client.left,
                client.bottom - client.top
            ));
            let style = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                self.form.hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
            ) as u32;
            let exstyle = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                self.form.hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE,
            ) as u32;
            out.push_str(&format!("window_style: 0x{style:08X}\n"));
            out.push_str(&format!("window_exstyle: 0x{exstyle:08X}\n"));
        }
        let children = crate::native::inspect::children(self.form.hwnd);
        out.push_str(&format!("native_child_windows: {}\n", children.len()));
        let mut by_class: HashMap<String, usize> = HashMap::new();
        for child in &children {
            *by_class.entry(child.class.clone()).or_default() += 1;
        }
        let mut classes: Vec<_> = by_class.into_iter().collect();
        classes.sort();
        out.push_str(&format!("native_classes: {classes:?}\n"));
        out.push_str("\n# native controls (HWND order, with AutoIt instance/source line)\n");
        for child in &children {
            let id = child.id as u32;
            let var = self.form.var_by_control_id(id).unwrap_or("");
            let instance = self.form.instance_by_control_id(id).unwrap_or("");
            let text = unsafe {
                let hwnd = child.hwnd as HWND;
                let len = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd);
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
        if let Some(model) = &self.model {
            out.push_str("\n# bound Product model\n");
            out.push_str(&format!("guid: {}\n", model.guid));
            out.push_str(&format!("name: {}\n", model.name));
            out.push_str(&format!("description: {}\n", model.description));
            out.push_str(&format!("description_guid: {}\n", model.description_guid));
            out.push_str(&format!("template: {}\n", model.template));
            out.push_str(&format!("object_id: {}\n", model.object_id));
            out.push_str(&format!("icon_filename: {}\n", model.icon_filename));
            out.push_str(&format!("price: {}\n", model.price));
            out.push_str(&format!("category_guid: {}\n", model.category_guid));
            out.push_str(&format!("civ_level: {}\n", model.civ_level));
            out.push_str(&format!("storage_level: {}\n", model.storage_level));
            out.push_str(&format!("regions: {:?}\n", model.regions));
            out.push_str(&format!(
                "production_regions: {:?}\n",
                model.production_regions
            ));
            out.push_str(&format!(
                "logistics: rail={} street={} strategic={} abstract={}\n",
                model.rail, model.street, model.strategic, model.abstract_good
            ));
            out.push_str(&format!("morale: {}\n", model.morale));
            out.push_str(&format!(
                "expedition: {:?}\n",
                model
                    .expedition
                    .iter()
                    .map(|slot| format!("{}={} ({})", slot.attribute, slot.amount, slot.label))
                    .collect::<Vec<_>>()
            ));
            out.push_str(&format!("warehouse_rows: {}\n", model.warehouse_rows.len()));
            out.push_str(&format!("trigger_mode: {:?}\n", model.trigger.mode));
            out.push_str(&format!("res_dir: {:?}\n", self.resources.res_dir));
            out.push_str(&format!(
                "editor_files: {:?}\n",
                self.resources.editor_files
            ));
            // Current control values read back from real Win32 controls.
            out.push_str(&format!("ctrl $IGUID: {:?}\n", self.form.text("$IGUID")));
            out.push_str(&format!("ctrl $INAME: {:?}\n", self.form.text("$INAME")));
            out.push_str(&format!("ctrl $IPRICE: {:?}\n", self.form.text("$IPRICE")));
            out.push_str(&format!("ctrl $IPRICE: {:?}\n", self.form.text("$IPRICE")));
            out.push_str(&format!(
                "ctrl $CBCATEGORYPRODUCT sel: {:?}\n",
                self.form.combo_selected("$CBCATEGORYPRODUCT")
            ));
            out.push_str(&format!(
                "ctrl $CBCIVLEVEL sel: {:?}\n",
                self.form.combo_selected("$CBCIVLEVEL")
            ));
            out.push_str(&format!(
                "ctrl $LPRODUCTLISTS rows: {}\n",
                self.form.listview_count("$LPRODUCTLISTS")
            ));
            out.push_str(&format!(
                "ctrl checked: region=[{},{},{},{}] prod=[{},{},{},{}] rail={} street={} strategic={} abstract={} trigger=[{},{},{},{}]\n",
                self.form.is_checked("$CMODERATE"),
                self.form.is_checked("$CCOLONY01"),
                self.form.is_checked("$CARCTIC"),
                self.form.is_checked("$CAFRICA"),
                self.form.is_checked("$CMODERATEPROD"),
                self.form.is_checked("$CCOLONY01PROD"),
                self.form.is_checked("$CARCTICPROD"),
                self.form.is_checked("$CAFRICAPROD"),
                self.form.is_checked("$CLOGRAIL"),
                self.form.is_checked("$CLOGSTREET"),
                self.form.is_checked("$CLOGSTRATEGIC"),
                self.form.is_checked("$CISABSTRACT"),
                self.form.is_checked("$CTRIGGERTRUE"),
                self.form.is_checked("$CTRIGGERPOPULATION"),
                self.form.is_checked("$CTRIGGEROBJECT"),
                self.form.is_checked("$CTRIGGERUNLOCK"),
            ));
            for (row_index, row) in model.warehouse_rows.iter().enumerate() {
                out.push_str(&format!(
                    "warehouse_row[{row_index}]: list={:?} id={} pos={:?} ctrl_cells={:?}\n",
                    row.list,
                    row.id,
                    row.pos,
                    self.form.listview_cells("$LPRODUCTLISTS", row_index, 3)
                ));
            }
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(&path, out) {
            eprintln!("could not write report {}: {error}", path.display());
        }
    }

    // -----------------------------------------------------------------
    // Test / evidence instrumentation
    // -----------------------------------------------------------------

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

    /// Test/evidence instrumentation: canned result for the next picker arm.
    #[doc(hidden)]
    pub fn test_set_picker_result(&mut self, guid: &str) {
        self.picker_seam.picked = Some(guid.to_owned());
    }

    /// Test/evidence instrumentation: click handler (`BN_CLICKED`).
    #[doc(hidden)]
    pub fn test_click(&mut self, var: &str) {
        if let Some(id) = self.form.control_id_for_var(var) {
            self.handle_command(id, 0);
        }
    }

    /// Test/evidence instrumentation: canned `IMPORTOBJECT` picker result
    /// (`None` = cancel, `Some(text)` = picked `name->guid` or GUID).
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

    /// Test/evidence instrumentation: writable `@ScriptDir` for Product exports.
    #[doc(hidden)]
    pub fn test_set_export_root(&mut self, root: &Path) {
        self.export_root_override = Some(root.to_path_buf());
    }

    /// Test/evidence instrumentation: set `$CURRENTICON` for export requests.
    #[doc(hidden)]
    pub fn test_set_current_icon(&mut self, icon: &str) {
        self.current_icon = Some(icon.to_owned());
    }

    /// Test/evidence instrumentation: trigger CHECKKEYBOARD handling (F9 etc.).
    #[doc(hidden)]
    pub fn test_key(&mut self, vk: u32, ctrl: bool) {
        self.handle_key(vk, ctrl);
    }
}

fn category_index_from_label(model: &ProductModel, texts: &GameTexts) -> Option<usize> {
    let _ = texts;
    model
        .category_options
        .iter()
        .position(|option| option.label == model.category_guid)
}

pub(crate) fn sanitize_file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_product_form(
    resources: &Resources,
    lang: Lang,
    manual_guid: bool,
    x: Option<i32>,
    y: Option<i32>,
) -> Result<NativeForm, String> {
    let mut window = PRODUCT_WINDOW;
    window.title = APP_TITLE;
    NativeForm::create(
        &window,
        PRODUCT_CONTROLS,
        PRODUCT_MENUS,
        resources,
        lang,
        CreateOptions {
            position: match (x, y) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            },
            owner: None,
            manual_guid,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        },
    )
}

/// `GETUSERVALUE` dialog (70586-70655): 300x110 layered popup owned by the
/// parent, `CREATEFRAME` chrome, centred label, input, OK/Cancel.
pub(crate) fn build_prompt(
    resources: &Resources,
    lang: Lang,
    parent: HWND,
    message: &str,
    default: &str,
) -> Result<Prompt, String> {
    let message_en: &'static str = Box::leak(message.to_owned().into_boxed_str());
    let default_en: &'static str = Box::leak(default.to_owned().into_boxed_str());
    let bookman = |pt: f32, weight: u16| FontSpec::new(pt, weight, "Bookman Old Style");
    let base = ControlSpec {
        instance: "",
        line: 0,
        function: "GETUSERVALUE",
        kind: Kind::Button,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
        style_value: -1,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font: bookman(10.0, 400),
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    };
    let pic = |instance: &'static str, line: u32, rect: Rect, image: &'static str| ControlSpec {
        instance,
        line,
        kind: Kind::Pic,
        rect,
        image,
        ..base
    };
    let label = ControlSpec {
        instance: "G0005",
        line: 70600,
        kind: Kind::Label,
        var: "$DEFINFOS",
        text_en: message_en,
        text_de: message_en,
        rect: Rect::new(8, 16, 284, 24),
        style_value: 1, // $SS_CENTER
        tooltip_en: message_en,
        tooltip_de: message_en,
        ..base
    };
    let input = ControlSpec {
        instance: "G0006",
        line: 70603,
        kind: Kind::Input,
        var: "$DUSERINPUT",
        text_en: default_en,
        text_de: default_en,
        rect: Rect::new(8, 36, 284, 24),
        ..base
    };
    let (ok_en, ok_de) = ("OK", crate::form::translation_de("OK").unwrap_or("OK"));
    let (cancel_en, cancel_de) = (
        "Cancel",
        crate::form::translation_de("Cancel").unwrap_or("Cancel"),
    );
    let ok = ControlSpec {
        instance: "G0007",
        line: 70617,
        kind: Kind::Button,
        var: "$_OK",
        text_en: ok_en,
        text_de: ok_de,
        rect: Rect::new(77, 70, 68, 24),
        style_value: 1, // $BS_DEFPUSHBUTTON (original BS_BITMAP defect fixed)
        tooltip_en: ok_en,
        tooltip_de: ok_de,
        ..base
    };
    let cancel = ControlSpec {
        instance: "G0008",
        line: 70618,
        kind: Kind::Button,
        var: "$_NO",
        text_en: cancel_en,
        text_de: cancel_de,
        rect: Rect::new(154, 70, 68, 24),
        style_value: 0,
        tooltip_en: cancel_en,
        tooltip_de: cancel_de,
        ..base
    };
    let specs: Vec<ControlSpec> = vec![
        // CREATEFRAME($GUIW, $GUIH) 67733-67739: back_s (top), w, e, s.
        pic("G0001", 67734, Rect::new(0, 0, 300, 4), "back_s.bmp"),
        pic("G0002", 67735, Rect::new(0, 0, 4, 110), "back_w.bmp"),
        pic("G0003", 67736, Rect::new(296, 0, 4, 110), "back_e.bmp"),
        pic("G0004", 67737, Rect::new(0, 106, 300, 4), "back_s.bmp"),
        label,
        input,
        ok,
        cancel,
    ];
    let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
    let window = WindowSpec {
        title: "",
        width: 300,
        height: 110,
        style: 0x8000_0000,
        exstyle: 0x0008_0000,
        color_key: 0x00FF_00FF,
        background: 0x00DA_CF_A7,
        function: "GETUSERVALUE",
        source_line: 70591,
    };
    let form = NativeForm::create(
        &window,
        specs,
        &[],
        resources,
        lang,
        CreateOptions {
            position: None,
            owner: Some(parent),
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(((1600 - 300) / 2, (692 - 110) / 2)),
        },
    )?;
    let value = form.text("$DUSERINPUT");
    form.set_focus_var("$DUSERINPUT");
    form.show();
    // Select the existing text so typing replaces it.
    if let Some(hwnd) = form.hwnd_by_var("$DUSERINPUT") {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                hwnd, 0x00B1, // EM_SETSEL
                0, -1,
            );
        }
    }
    Ok(Prompt {
        form,
        message: message.to_owned(),
        value,
        done: false,
        accepted: false,
    })
}

impl Prompt {
    pub(crate) fn finish_ok(&mut self) {
        self.value = self.form.text("$DUSERINPUT");
        if self.value.is_empty() {
            return;
        }
        self.done = true;
        self.accepted = true;
    }

    /// Feed one event to the GETUSERVALUE prompt (Enter/Esc/OK/Cancel/close).
    pub(crate) fn handle_event(&mut self, event: UiEvent) {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Key { vk, .. } => match vk {
                0x0D => self.finish_ok(),
                0x1B => {
                    self.done = true;
                    self.accepted = false;
                }
                _ => {}
            },
            UiEvent::Close { window } if window == hwnd => {
                self.done = true;
                self.accepted = false;
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                if let Some(var) = self.form.var_by_control_id(id) {
                    if var == "$DUSERINPUT" && code == 0x0300 {
                        self.value = self.form.text("$DUSERINPUT");
                    } else if code == 0 {
                        match var {
                            "$_OK" => self.finish_ok(),
                            "$_NO" => {
                                self.done = true;
                                self.accepted = false;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Native Save-As dialog (`GetSaveFileNameW`).
pub(crate) fn save_file_dialog(owner: HWND, default_name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_EXPLORER, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };
    let mut file = [0u16; 1024];
    for (slot, unit) in file.iter_mut().zip(default_name.encode_utf16()) {
        *slot = unit;
    }
    let filter: Vec<u16> = "ModOps XML (*.xml)\0*.xml\0All files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = wide("Save product as ModOps XML (SAVEPRODUCT XML part)");
    let extension = wide("xml");
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.lpstrDefExt = extension.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

/// Format translation for tests and evidence helpers.
pub fn lang_label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "English",
        Lang::German => "German",
    }
}

/// `GT` label helper for the app.
pub fn tr(lang: Lang, key: &str) -> String {
    translate(lang, key)
}

/// Resolve a region token (`Moderate` etc.) for UI strings.
pub fn region_label(lang: Lang, index: usize) -> String {
    REGION_NAMES
        .get(index)
        .map(|region| translate(lang, region))
        .unwrap_or_default()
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

/// First free GUID that is neither in the catalog nor in `used`.
pub(crate) fn free_text_guid(
    loaded: &crate::loader::LoadedCatalog,
    allocator: Option<&GuidAllocator>,
    used: &[u32],
) -> String {
    let guid = crate::product::free_guid_with_extra(loaded, allocator, used);
    let Ok(mut value) = guid.parse::<u32>() else {
        return guid;
    };
    // The legacy base allocation ignores `used`.
    while used.contains(&value)
        || loaded
            .catalog
            .assets
            .iter()
            .any(|a| a.guid == value.to_string())
    {
        value += 1;
    }
    value.to_string()
}

/// `SAVEPRODUCT` 56129–56175: put the product into every selected warehouse
/// list and into the global storage list `120055`.
///
/// Each list gets the original add / remove / add sequence, which moves an
/// existing entry instead of duplicating it. A row with a position inserts
/// before that product.
fn product_list_modops(
    guid: &str,
    rows: &[crate::product::WarehouseRow],
) -> Result<String, String> {
    fn numeric<'a>(value: &'a str, what: &str) -> Result<&'a str, String> {
        let value = value.trim();
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(value)
        } else {
            Err(format!("invalid {what} {value:?}"))
        }
    }
    let guid = numeric(guid, "product GUID")?;
    let mut out = String::new();
    let mut entry = |list: &str, path: &str, position: &str| {
        let item = format!("<Item>\n<Product>{guid}</Product>\n</Item>\n</ModOp>\n");
        out.push_str(&format!(
            "<ModOp Type=\"add\" GUID=\"{list}\" Path=\"{path}\">\n{item}"
        ));
        out.push_str(&format!(
            "<ModOp Type=\"remove\" GUID=\"{list}\" Path=\"{path}/Item[Product={guid}]\" />\n"
        ));
        if position.is_empty() {
            out.push_str(&format!(
                "<ModOp Type=\"add\" GUID=\"{list}\" Path=\"{path}\">\n{item}"
            ));
        } else {
            out.push_str(&format!(
                "<ModOp Type=\"addPrevSibling\" GUID=\"{list}\" Path=\"{path}/Item[Product='{position}']\">\n{item}"
            ));
        }
    };
    for row in rows {
        let list = numeric(&row.id, "warehouse list GUID")?;
        let position = match row.pos.trim() {
            "" => "",
            position => numeric(position, "warehouse list position")?,
        };
        entry(list, "/Values/ProductList/List", position);
    }
    entry("120055", "/Values/ProductStorageList/ProductList", "");
    Ok(out)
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
) -> Result<(String, Vec<String>, String), String> {
    let Ok(number) = object_guid.trim().parse::<u32>() else {
        return Ok((output.to_owned(), Vec::new(), String::new()));
    };
    let asset = modtool_mods::Guid::new(number);
    if !crate::trigger_output::should_output_triggers(
        asset,
        modtool_features::export::BASE_GUID_LOWEST,
    ) {
        return Ok((output.to_owned(), Vec::new(), String::new()));
    }
    let state = trigger_output_state_from_ui(ui_state);
    let options = crate::trigger_output::OutputTriggersOptions::new();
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

/// `SAVEDEMANDDATA($FNAME1, "")` fragment for the Product export (56238–56309):
/// empty when no demand editor exists; `Err` when the working demands file is
/// unavailable (the export then proceeds without demand ModOps and notes it).
fn product_demand_fragment(
    demand: Option<&crate::product_demand::PopulationDemandEditor>,
) -> Result<String, String> {
    match demand {
        Some(demand) => Ok(demand.demand_data_plan()?.to_fragment_xml()),
        None => Ok(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demand_ui::DemandLayout;
    use crate::product_demand::PopulationDemandEditor;
    use std::path::Path;

    /// The Product export appends the `SAVEDEMANDDATA` ModOps plan
    /// (56238–56309, 71753) built from the demand editor's working copy.
    #[test]
    fn product_demand_fragment_emits_savedemanddata_modops() {
        let template = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ModTool_5.5/ModTool/EditorFiles/Population/000000 [Demands].xml");
        if !template.is_file() {
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let population = dir.path().join("EditorFiles").join("Population");
        fs::create_dir_all(&population).expect("population dir");
        fs::copy(&template, population.join("000000 [Demands].xml")).expect("copy demands");
        let mut demand = PopulationDemandEditor::new(DemandLayout::new(dir.path()));
        demand.set_product_guid("114890");
        let report = demand.refresh_demand().expect("refresh demand");
        assert!(!report.rows.is_empty());
        demand.select_index(0);
        demand.set_value(3, "7");
        let _ = demand.save_demand_values();
        let fragment = product_demand_fragment(Some(&demand)).expect("demand fragment");
        assert!(
            fragment.contains("<ModOp Type=\"addnextsibling\" GUID=\"112642\""),
            "{fragment}"
        );
        assert!(fragment.contains("<Product>114890</Product>"), "{fragment}");
        assert!(
            fragment.contains("<MoneyValue>7</MoneyValue>"),
            "{fragment}"
        );
        assert_eq!(product_demand_fragment(None).unwrap(), "");
    }

    /// `SAVEMODTOOLDATA` (48733–48851): the shared helper inserts the
    /// `<ModTool>` block inside the first `<ModOp>/<Asset>` with the shared
    /// version/author/trigger values and the editor-specific fields.
    #[test]
    fn export_modtool_block_inserts_shared_and_editor_fields() {
        let mut output = "<?xml version=\"1.0\"?>\n<!-- Author: Pogobuckel -->\n<ModOps>\n<ModOp GUID='114341' Type=\"addNextSibling\">\n<Asset>\n<Template>Product</Template>\n<Values>\n<Standard><GUID>1400000000</GUID><Name>Test</Name></Standard>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n".to_owned();
        let author = "Fallback Author".to_owned();
        let data = modtool_features::export::ModToolData {
            product_lists: vec![("112790".to_owned(), "1".to_owned())],
            regions: Some(modtool_features::export::region_string(
                true, false, false, false,
            )),
            ..base_modtool_data(&author, crate::trigger_output::TriggerState::default())
        };
        let mut notes = Vec::new();
        apply_export_modtool_block(
            &mut output,
            modtool_mods::compiler::LegacyEditor::Product,
            &data,
            &author,
            &mut notes,
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert!(output.contains("<ModToolVersion>24.10.2022</ModToolVersion>"));
        assert!(output.contains("<ModToolTrigger>"), "{output}");
        assert!(output.contains("<ModToolAuthor>Fallback Author</ModToolAuthor>"));
        assert!(output.contains("<ModToolProductList>112790;1</ModToolProductList>"));
        assert!(output.contains("<ModToolRegions>Moderate</ModToolRegions>"));
        let doc = modtool_core::asset_xml::Document::parse(&output).expect("valid XML");
        let root = doc.root_element().expect("ModOps root");
        let modop = doc.child(root, "ModOp").expect("first ModOp");
        let asset = doc.child(modop, "Asset").expect("first Asset");
        assert_eq!(doc.children_named(asset, "ModTool").count(), 1);
        assert!(crate::packaging::validate_export_modops(&output).is_ok());
    }

    const PRODUCT_PICKER_ASSETS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetList>
  <Assets>
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard>
          <GUID>1010253</GUID>
          <Name>cotton</Name>
          <IconFilename>data/ui/2kimages/main/3dicons/icon_cotton.png</IconFilename>
          <InfoDescription>11787</InfoDescription>
        </Standard>
        <Product>
          <ProductCategory>11702</ProductCategory>
          <BasePrice>5</BasePrice>
          <CivLevel>2</CivLevel>
          <AssociatedRegion>Moderate</AssociatedRegion>
        </Product>
      </Values>
    </Asset>
    <Asset>
      <Template>Product</Template>
      <Values>
        <Standard>
          <GUID>1010254</GUID>
          <Name>clothes</Name>
          <IconFilename>data/ui/2kimages/main/3dicons/icon_clothes.png</IconFilename>
          <InfoDescription>11787</InfoDescription>
        </Standard>
        <Product>
          <ProductCategory>11703</ProductCategory>
          <BasePrice>10</BasePrice>
          <CivLevel>2</CivLevel>
          <AssociatedRegion>Moderate</AssociatedRegion>
        </Product>
        <FactoryBase>
          <FactoryInputs><Item><Product>1010253</Product><Amount>1</Amount></Item></FactoryInputs>
          <FactoryOutputs><Item><Product>1010253</Product><Amount>1</Amount></Item></FactoryOutputs>
        </FactoryBase>
      </Values>
    </Asset>
    <Asset>
      <Template>FarmBuilding</Template>
      <Values>
        <Standard>
          <GUID>1010262</GUID>
          <Name>grain_farm</Name>
          <InfoDescription>11787</InfoDescription>
        </Standard>
        <Building><AssociatedRegions>Moderate</AssociatedRegions></Building>
        <FactoryBase>
          <FactoryOutputs><Item><Product>1010253</Product><Amount>1</Amount></Item></FactoryOutputs>
          <CycleTime>60</CycleTime>
        </FactoryBase>
      </Values>
    </Asset>
    <Asset>
      <Template>Text</Template>
      <Values>
        <Standard><GUID>11787</GUID></Standard>
        <Text><LocaText><English><Text>inline description</Text></English></LocaText></Text>
      </Values>
    </Asset>
  </Assets>
</AssetList>
"#;

    const PRODUCT_PICKER_TEXTS: &str = r#"<TextExport><Texts>
  <Text><GUID>1010253</GUID><Text>Cotton</Text></Text>
  <Text><GUID>1010254</GUID><Text>Clothes</Text></Text>
  <Text><GUID>11787</GUID><Text>inline description</Text></Text>
  <Text><GUID>11702</GUID><Text>Resource</Text></Text>
  <Text><GUID>11703</GUID><Text>Luxury</Text></Text>
</Texts></TextExport>
"#;

    /// Wave 7a Product picker arms: `$BTOBJID` over `product_ids.cache`
    /// (71689–71693) and `$BTFINDPRODUCER` / `$BTFINDCONSUMER`
    /// (71667–71670 → `SHOWPRODUCER` / `SHOWCOSUMENTS`, 43794–43807).
    #[test]
    fn product_picker_arms_update_object_id_and_load_related_assets() {
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = dir.path().join("assets.xml");
        fs::write(&assets, PRODUCT_PICKER_ASSETS).expect("write assets");
        let texts = dir.path().join("texts_english.xml");
        fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
        let opts = LaunchOptions {
            editor: EditorKind::Product,
            assets: Some(assets),
            texts: Some(texts),
            guid: Some("1010253".to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        };
        let mut app = App::new(opts).expect("App::new");
        assert_eq!(app.run_loop(), None);
        assert_eq!(app.form.text("$IGUID"), "1010253");
        assert_eq!(app.model.as_ref().expect("model").guid, "1010253");

        app.test_set_picker_result("KontorSlot");
        app.test_click("$BTOBJID");
        assert_eq!(app.form.text("$BTOBJID"), "KontorSlot");
        assert_eq!(app.model.as_ref().expect("model").object_id, "KontorSlot");

        // Producer query: 1010254 outputs 1010253 → picker → LOADOBJECT.
        app.test_set_picker_result("1010254");
        app.test_click("$BTFINDPRODUCER");
        assert_eq!(app.form.text("$IGUID"), "1010254");
        assert_eq!(app.form.text("$INAME"), "Clothes");
        assert_eq!(app.model.as_ref().expect("model").guid, "1010254");

        // Consumer query from 1010253: 1010254 consumes 1010253.
        app.test_load_finder_result("1010253");
        assert_eq!(app.model.as_ref().expect("model").guid, "1010253");
        app.test_set_picker_result("1010254");
        app.test_click("$BTFINDCONSUMER");
        assert_eq!(app.form.text("$IGUID"), "1010254");
        assert_eq!(app.model.as_ref().expect("model").guid, "1010254");

        // Wave 7b: `IMPORTOBJECT()` (49386–49394) via F9 / Ctrl+O / `$DEFIMPORT`.
        app.test_set_import_result(Some("Cotton->1010253"));
        app.test_key(0x78, false); // F9
        assert_eq!(app.form.text("$IGUID"), "1010253");
        assert_eq!(app.model.as_ref().expect("model").guid, "1010253");
        app.test_set_import_result(None);
        app.test_key(0x4F, true); // Ctrl+O cancel keeps the binding
        assert_eq!(app.model.as_ref().expect("model").guid, "1010253");
        app.test_set_import_result(Some("Clothes->1010254"));
        app.test_click("$DEFIMPORT");
        assert_eq!(app.model.as_ref().expect("model").guid, "1010254");
        // Persistent $G_HISTORY receives every locally loaded GUID.
        assert!(app.history.contains("1010253"), "initial bind recorded");
        assert!(app.history.contains("1010254"), "import/load recorded");

        // Cross-editor handoff: a FarmBuilding GUID queues the GUID and asks
        // the outer loop for the Farm editor instead of loading locally.
        let _guard = lock_pending_load_guid_for_test();
        let _ = take_pending_load_guid();
        app.test_load_finder_result("1010262");
        assert_eq!(app.next_editor, Some(EditorKind::Farm));
        assert_eq!(take_pending_load_guid().as_deref(), Some("1010262"));
        assert_eq!(
            app.model.as_ref().expect("model").guid,
            "1010254",
            "local Product load is skipped on cross-editor handoff"
        );
    }

    #[test]
    fn template_editor_kind_and_import_text_parsing_follow_source_mapping() {
        assert_eq!(template_editor_kind("Product"), Some(EditorKind::Product));
        for template in ["FarmBuilding", "FarmBuilding7", "FreeAreaBuilding"] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Farm),
                "{template}"
            );
        }
        for template in ["FactoryBuilding7", "SlotFactoryBuilding7", "Recipe"] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Factory),
                "{template}"
            );
        }
        for template in [
            "GuildhouseItem",
            "HarborOfficeItem",
            "CultureItem",
            "ShipSpecialist",
            "TownhallItem",
            "ItemSpecialAction",
            "CultureBuff",
            "UnknownItem",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Item),
                "{template}"
            );
        }
        for template in [
            "TradeShip",
            "AirShip",
            "WarShip",
            "TradeShipPermit",
            "DivingBellShip",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Vehicle),
                "{template}"
            );
        }
        for template in [
            "Guildhouse",
            "Warehouse",
            "PowerplantBuilding",
            "PublicServiceBuilding",
            "CityInstitutionBuilding",
            "HarborDepot",
            "Shipyard",
            "Heater_Arctic",
            "Market",
        ] {
            assert_eq!(
                template_editor_kind(template),
                Some(EditorKind::Public),
                "{template}"
            );
        }
        assert_eq!(template_editor_kind("Text"), None);
        assert_eq!(template_editor_kind("UnknownBuilding"), None);
        assert_eq!(
            template_editor_kind("HeavyFactoryBuilding"),
            Some(EditorKind::Factory)
        );
        assert_eq!(
            template_editor_kind("HeavyFreeAreaBuilding"),
            Some(EditorKind::Farm)
        );
        assert_eq!(template_editor_kind("ProductList"), None);
        assert_eq!(template_editor_kind(""), None);
        assert_eq!(
            parse_import_guid("Cotton->1010253").as_deref(),
            Some("1010253")
        );
        assert_eq!(parse_import_guid("1010253").as_deref(), Some("1010253"));
        assert_eq!(
            parse_import_guid("A->B;1010253").as_deref(),
            Some("1010253")
        );
        assert_eq!(parse_import_guid("   "), None);
    }

    #[test]
    fn startup_due_skips_evidence_and_skip_startup_launches() {
        let base = LaunchOptions::default();
        assert!(startup_due(&base));
        let mut options = base.clone();
        options.skip_startup = true;
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.auto_close_ms = Some(1);
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.exit_after_bind = true;
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.dump_report = Some(PathBuf::from("report.txt"));
        assert!(!startup_due(&options));
        let mut options = base.clone();
        options.auto_save = Some(PathBuf::from("out.xml"));
        assert!(!startup_due(&options));
        let mut options = base;
        options.no_load = true;
        assert!(!startup_due(&options));

        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            welcome_anchor_if_due_at(dir.path(), Lang::English).as_deref(),
            Some("#welcome")
        );
        assert!(dir.path().join("no_welcome").is_file());
        assert_eq!(welcome_anchor_if_due_at(dir.path(), Lang::English), None);
    }

    #[test]
    fn closing_a_side_window_returns_to_the_main_editor() {
        for side in [EditorKind::Docklands, EditorKind::Research, EditorKind::WorldMap] {
            assert_eq!(
                editor_after_close(side, Some(EditorKind::Farm)),
                Some(EditorKind::Farm)
            );
            assert_eq!(editor_after_close(side, None), None);
        }
        assert_eq!(
            editor_after_close(EditorKind::Farm, Some(EditorKind::Farm)),
            None
        );
    }

    #[test]
    fn finish_startup_session_saves_exit_ini_clears_marker_and_refuses_shipped_tree() {
        use modtool_features::settings::{AppMode, Settings, clear_app_running, mark_app_running};
        use modtool_features::translation::Language;

        let dir = tempfile::tempdir().expect("tempdir");
        let app = dir.path().join("app");
        let mut startup = Settings {
            language: Language::German,
            game_language: Language::German.game_language(),
            app_mode: AppMode::Product,
            window_x: 2587,
            window_y: 27,
            auto_install_models: true,
            ..Settings::default()
        };
        startup.save(&app).expect("save startup ini");
        mark_app_running(&app).expect("mark running");
        assert!(app.join("Temp/app_running").is_file());

        let resources = Resources::default();
        let plan = finish_startup_session(
            &app,
            &resources,
            Lang::English,
            EditorKind::Public,
            Some((2633, 73)),
        )
        .expect("finish startup session");
        assert!(plan.running_marker_removed);
        assert!(!app.join("Temp/app_running").exists());
        assert!(!clear_app_running(&app).expect("second clear is a no-op"));
        let load = Settings::load(&app).expect("load exit ini");
        assert_eq!(load.settings.language, Language::English);
        assert_eq!(load.settings.game_language.as_str(), "english");
        assert_eq!(load.settings.app_mode, AppMode::Public);
        assert_eq!((load.settings.window_x, load.settings.window_y), (2633, 73));
        assert!(load.settings.auto_install_models);
        let text = fs::read_to_string(app.join("AssetEditor.ini")).expect("read exit ini");
        for line in [
            "lang_gui=0",
            "lang=english",
            "appmode=6",
            "screenX=2633",
            "screenY=73",
            "autoinstallmodels=1",
        ] {
            assert!(
                text.contains(&format!("{line}\r\n")),
                "missing {line}: {text}"
            );
        }

        // The RAII guard performs the same cleanup on drop (including error and
        // normal returns in `run`). Without a UI language change the separately
        // configured game language is preserved.
        let mut configured = load.settings.clone();
        configured.language = Language::German;
        configured.game_language =
            modtool_features::translation::GameLanguage::new("french").expect("game language");
        configured.app_mode = AppMode::Product;
        configured.save(&app).expect("save second startup ini");
        mark_app_running(&app).expect("mark running again");
        {
            let _guard = StartupExitGuard::new(
                app.clone(),
                Resources::default(),
                Lang::German,
                EditorKind::Item,
            );
        }
        assert!(!app.join("Temp/app_running").exists());
        let load = Settings::load(&app).expect("load guard exit ini");
        assert_eq!(load.settings.app_mode, AppMode::Item);
        assert_eq!(load.settings.language, Language::German);
        assert_eq!(load.settings.game_language.as_str(), "french");

        // Any path inside the read-only shipped ModTool_5.5/ tree is refused
        // and the marker is not touched.
        let workspace = dir.path().join("workspace");
        let shipped_app = workspace.join("ModTool_5.5").join("ModTool");
        fs::create_dir_all(shipped_app.join("Temp")).expect("create shipped-like dir");
        fs::write(shipped_app.join("Temp/app_running"), b"marker").expect("write marker");
        fs::write(shipped_app.join("AssetEditor.ini"), b"lang_gui=1\r\n").expect("write ini");
        let mut shipped_resources = Resources::default();
        shipped_resources.workspace_root = Some(workspace.clone());
        let error = finish_startup_session(
            &shipped_app,
            &shipped_resources,
            Lang::English,
            EditorKind::Public,
            Some((1, 2)),
        )
        .expect_err("shipped tree refused");
        assert!(error.contains("read-only shipped ModTool tree"), "{error}");
        assert_eq!(
            fs::read(shipped_app.join("AssetEditor.ini")).expect("ini untouched"),
            b"lang_gui=1\r\n"
        );
        assert!(shipped_app.join("Temp/app_running").is_file());
        assert_eq!(app_mode_for_editor(EditorKind::Farm), Some(AppMode::Farm));
        assert_eq!(
            app_mode_for_editor(EditorKind::Factory),
            Some(AppMode::Factory)
        );
        assert_eq!(
            app_mode_for_editor(EditorKind::Vehicle),
            Some(AppMode::Vehicle)
        );
        assert_eq!(app_mode_for_editor(EditorKind::Docklands), None);
    }

    #[test]
    fn apply_about_outcome_arms_in_process_restart_and_prepares_restart_plan() {
        use modtool_features::settings::{Settings, mark_app_running};
        let dir = tempfile::tempdir().expect("tempdir");
        let workspace = dir.path().join("ws");
        let mut resources = Resources::default();
        resources.workspace_root = Some(workspace);
        let app_dir = crate::settings_ui::settings_app_root(&resources);
        fs::create_dir_all(app_dir.join("Temp")).expect("temp dir");
        mark_app_running(&app_dir).expect("mark running");
        assert!(app_dir.join("Temp/app_running").is_file());
        let outcome = crate::settings_ui::AboutOutcome {
            settings: Settings::default(),
            close_reason: crate::settings_ui::AboutClose::Restart,
            requests: Vec::new(),
            handled_requests: Vec::new(),
            notices: Vec::new(),
            maintenance: None,
            underscore: None,
            released_guids: None,
            restart_requested: true,
            saved: None,
        };
        let _ = take_in_process_restart();
        let mut notices: Vec<String> = Vec::new();
        assert!(apply_about_outcome(&resources, &outcome, |notice| {
            notices.push(notice.to_owned());
        }));
        assert!(notices.is_empty(), "{notices:?}");
        assert!(take_in_process_restart(), "run() is asked to restart");
        assert!(!take_in_process_restart(), "flag is consumed once");
        assert!(!app_dir.join("Temp/app_running").exists());
        assert!(app_dir.join("AssetEditor.ini").is_file());
    }

    /// `(type, list GUID, path, product)` of every ModOp on a product list.
    fn product_list_operations(xml: &str) -> Vec<[String; 4]> {
        let document = modtool_core::asset_xml::Document::parse(xml).expect("valid XML");
        let root = document.root_element().expect("ModOps");
        document
            .children_named(root, "ModOp")
            .filter_map(|node| {
                let attribute = |name: &str| {
                    document
                        .attrs(node)
                        .iter()
                        .find(|attr| attr.name() == name)
                        .map(|attr| attr.value().to_string())
                        .unwrap_or_default()
                };
                let path = attribute("Path");
                (path.starts_with("/Values/ProductList/")
                    || path.starts_with("/Values/ProductStorageList/"))
                .then(|| {
                    [
                        attribute("Type").to_lowercase(),
                        attribute("GUID"),
                        path,
                        document
                            .path_text(node, &["Item", "Product"])
                            .map(|text| text.trim().to_owned())
                            .unwrap_or_default(),
                    ]
                })
            })
            .collect()
    }

    /// The clone exported by the original ModTool 5.5 (`Beweis Getreide`)
    /// compared with the same clone exported by the port.
    #[test]
    fn product_clone_export_matches_the_original_tool() {
        let original = include_str!("../tests/fixtures/original_product_clone.xml");
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = dir.path().join("assets.xml");
        fs::write(&assets, PRODUCT_PICKER_ASSETS).unwrap();
        let texts = dir.path().join("texts_english.xml");
        fs::write(&texts, PRODUCT_PICKER_TEXTS).unwrap();
        let mut app = App::new(LaunchOptions {
            editor: EditorKind::Product,
            assets: Some(assets),
            texts: Some(texts),
            guid: Some("1010253".to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        })
        .expect("App::new");
        app.run_loop();
        app.test_set_export_root(&dir.path().join("app"));
        let icon = dir.path().join("my_custom.png");
        fs::write(&icon, b"PNGDATA").unwrap();
        app.current_icon = Some(icon.to_string_lossy().into_owned());
        {
            let model = app.model.as_mut().unwrap();
            model.guid = "1400000000".to_owned();
            model.name = "Beweis Getreide".to_owned();
            model.description = "My new description".to_owned();
            model.warehouse_rows = ["502037", "501959", "502004", "502023", "502233", "502018"]
                .map(|id| crate::product::WarehouseRow {
                    list: id.to_owned(),
                    id: id.to_owned(),
                    pos: String::new(),
                })
                .to_vec();
        }
        let request = app.build_create_mod_request().expect("request");
        let built = modtool_features::export::build_mod(&request.export).expect("build");
        let read = |path: &str| fs::read_to_string(built.mod_dir.join(path)).expect(path);
        let exported = read("data/config/export/main/asset/assets.xml");

        let expected = product_list_operations(original);
        assert_eq!(expected.len(), 21);
        assert_eq!(product_list_operations(&exported), expected);
        let icon_line =
            "<IconFilename>data/modgraphics/icons/icon_beweis_getreide.png</IconFilename>";
        assert!(original.contains(icon_line));
        assert!(exported.contains(icon_line), "{exported}");
        assert!(
            built
                .mod_dir
                .join("data/modgraphics/icons/icon_beweis_getreide.png")
                .is_file()
        );
        assert_eq!(exported.matches("<ModTool>").count(), 1);

        // The changed description has its own GUID and text.
        let description = app.model.as_ref().unwrap().description_guid.clone();
        assert!(description.parse::<u32>().unwrap() > 1_400_000_000);
        assert!(exported.contains(&format!("<InfoDescription>{description}</InfoDescription>")));
        let texts = read("data/config/gui/texts_english.xml");
        assert!(
            texts.contains(&format!("<GUID>{description}</GUID>")),
            "{texts}"
        );
        assert!(texts.contains("My new description"), "{texts}");

        // Exporting again keeps the GUID.
        app.build_create_mod_request().expect("second request");
        assert_eq!(app.model.as_ref().unwrap().description_guid, description);
    }

    #[test]
    fn product_export_checks_final_aw_folder_overwrite_and_removes_old_guid_wrappers() {
        // Sandbox under target/tmp (never the shipped tree, never %TEMP%).
        let scratch =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/wave7b-product-export");
        let _ = fs::remove_dir_all(&scratch);
        let fixture = scratch.join("fixture");
        fs::create_dir_all(&fixture).expect("create fixture dir");
        let assets = fixture.join("assets.xml");
        fs::write(&assets, PRODUCT_PICKER_ASSETS).expect("write assets");
        let texts = fixture.join("texts_english.xml");
        fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
        let export_root = scratch.join("app");
        let opts = LaunchOptions {
            editor: EditorKind::Product,
            assets: Some(assets),
            texts: Some(texts),
            guid: Some("1010253".to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        };
        let mut app = App::new(opts).expect("App::new");
        assert_eq!(app.run_loop(), None);
        assert_eq!(app.form.text("$IGUID"), "1010253");
        app.test_set_export_root(&export_root);

        // 1. The F14 request built from the current Product model derives the
        // final folder name with the Moderate region suffix (`_aw`, CREATEMOD
        // 53169–53174), not the unsuffixed object name checked at 56187.
        let icon = scratch.join("icon_cotton.png");
        fs::write(&icon, b"\x89PNG\r\n\x1a\n").expect("write icon");
        app.test_set_current_icon(&icon.to_string_lossy());
        let mut request = app.build_create_mod_request().expect("build F14 request");
        assert_eq!(request.export.icon_source.as_deref(), Some(icon.as_path()));
        assert!(app.test_last_create_request().is_some());
        assert_eq!(
            request.export.editor,
            modtool_mods::compiler::LegacyEditor::Product
        );
        assert_eq!(request.export.object_name, "Cotton");
        assert_eq!(request.export.object_guid, "1010253");
        assert_eq!(request.export.region, "Moderate");
        assert_eq!(request.export.modtool.regions.as_deref(), Some("Moderate"));
        match &request.export.save {
            modtool_features::export::SaveXml::Inline(xml) => {
                assert!(xml.contains("<ModTool>"), "{xml}");
                assert!(xml.contains("<GUID>1010253</GUID>"), "{xml}");
            }
            other => panic!("expected inline save XML, got {other:?}"),
        }
        let plan = modtool_features::export::plan_export(&request.export).expect("preflight");
        assert!(plan.folder_name.ends_with("_aw"), "{}", plan.folder_name);
        assert_eq!(plan.folder_name, "_cotton_aw");
        assert_eq!(
            plan.mod_dir,
            export_root.join("new_mods").join(&plan.folder_name)
        );
        // Keep the dialog offline: no game install target in this test.
        request.install.auto_install = false;
        request.install.mods_dir = None;
        let resources = app.resources.clone();
        let mut dialog = crate::createmod_ui::CreateModDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &request,
        )
        .expect("F14 dialog opens");
        assert!(dialog.test_click("$BTSAVE_SAVE"));
        let first = dialog.result.take().expect("first F14 save result");
        drop(dialog);
        let first_folder = first.mod_dir.clone();
        assert_eq!(first.folder_name, plan.folder_name);
        assert_eq!(first_folder, plan.mod_dir);
        let assets_path = first_folder.join("data/config/export/main/asset/assets.xml");
        assert!(assets_path.is_file(), "{}", assets_path.display());
        let exported_xml = fs::read_to_string(&assets_path).expect("read exported assets");
        assert!(exported_xml.contains("<ModTool>"), "{exported_xml}");
        assert!(
            exported_xml.contains("<GUID>1010253</GUID>"),
            "{exported_xml}"
        );
        let tag = fs::read_to_string(first_folder.join("modtool.tag")).expect("read modtool.tag");
        assert!(tag.contains("Product"), "{tag}");
        assert!(
            first_folder
                .join("data/config/gui/texts_english.xml")
                .is_file()
        );
        assert!(
            first
                .files
                .iter()
                .any(|file| file == "data/modgraphics/icons/icon_cotton.png"),
            "{:?}",
            first.files
        );
        assert_eq!(first.texts_files, 11);
        assert!(!first.replaced_existing);
        assert_eq!(first.overwritten_guid, None);
        assert_eq!(first.removed_wrappers, 0);

        // Mark the old folder + add MODDELETE-style wrappers for its GUID and
        // an unrelated decoy wrapper.
        let marker = first_folder.join("old_marker.txt");
        fs::write(&marker, b"old").expect("write marker");
        let wrappers = export_root.join("EditorFiles");
        fs::create_dir_all(wrappers.join("_tAll")).expect("create wrappers _tAll");
        fs::create_dir_all(wrappers.join("Population")).expect("create wrappers Population");
        let old_wrapper = wrappers.join("_tAll/1010253 [Cotton_MOD].xml");
        let nested_wrapper = wrappers.join("Population/1010253 [Pop_MOD].xml");
        let other_wrapper = wrappers.join("_tAll/1010254 [Clothes_MOD].xml");
        fs::write(&old_wrapper, b"<ModOps/>").expect("write old wrapper");
        fs::write(&nested_wrapper, b"<ModOps/>").expect("write nested wrapper");
        fs::write(&other_wrapper, b"<ModOps/>").expect("write other wrapper");

        // 2. Second export: declining leaves `<base>_aw` and its wrappers as-is.
        let mut dialog = crate::createmod_ui::CreateModDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &request,
        )
        .expect("F14 dialog reopens");
        assert!(dialog.plan().exists);
        dialog.set_overwrite_confirm(|folder, _lang| {
            assert_eq!(
                folder, "_cotton_aw",
                "ASKOVERWRITE uses the suffixed folder"
            );
            false
        });
        assert!(dialog.test_click("$BTSAVE_SAVE"));
        assert!(dialog.done && dialog.cancelled && dialog.result.is_none());
        drop(dialog);
        assert!(marker.is_file());
        assert!(old_wrapper.is_file());
        assert!(nested_wrapper.is_file());
        assert!(other_wrapper.is_file());

        // 3. Confirming asks about the suffixed folder, removes the old
        // Standard/GUID wrappers via MODDELETE and replaces the folder.
        app.model.as_mut().expect("model").price = "99".to_owned();
        let mut request = app.build_create_mod_request().expect("second F14 request");
        request.install.auto_install = false;
        request.install.mods_dir = None;
        let mut dialog = crate::createmod_ui::CreateModDialog::open(
            std::ptr::null_mut(),
            Lang::English,
            &resources,
            &request,
        )
        .expect("F14 dialog reopens for replace");
        dialog.set_overwrite_confirm(|folder, _lang| folder == "_cotton_aw");
        assert!(dialog.test_click("$BTSAVE_SAVE"));
        let replaced = dialog.result.take().expect("replace result");
        drop(dialog);
        assert_eq!(replaced.mod_dir, first_folder);
        assert_eq!(replaced.folder_name, "_cotton_aw");
        assert!(replaced.replaced_existing);
        assert_eq!(replaced.overwritten_guid.as_deref(), Some("1010253"));
        assert_eq!(replaced.removed_wrappers, 2);
        assert!(
            replaced
                .notes
                .iter()
                .any(|note| note.contains("1010253") && note.contains("wrapper")),
            "{:?}",
            replaced.notes
        );
        assert!(!marker.exists(), "old folder contents were replaced");
        assert!(
            !old_wrapper.exists(),
            "MODDELETE removed the old GUID wrapper"
        );
        assert!(!nested_wrapper.exists(), "MODDELETE is recursive");
        assert!(other_wrapper.is_file(), "unrelated wrapper kept");
        let replaced_xml = fs::read_to_string(&assets_path).expect("read replaced assets");
        assert!(
            replaced_xml.contains("<BasePrice>99</BasePrice>"),
            "{replaced_xml}"
        );

        let _ = fs::remove_dir_all(&scratch);
    }

    #[test]
    fn product_quick_save_on_close_and_startup_def_load_restore_form() {
        let dir = tempfile::tempdir().expect("tempdir");
        let assets = dir.path().join("assets.xml");
        fs::write(&assets, PRODUCT_PICKER_ASSETS).expect("write assets");
        let texts = dir.path().join("texts_english.xml");
        fs::write(&texts, PRODUCT_PICKER_TEXTS).expect("write texts");
        let quick_root = dir.path().join("quicksave");
        let make_opts = |guid: &str| LaunchOptions {
            editor: EditorKind::Product,
            assets: Some(assets.clone()),
            texts: Some(texts.clone()),
            guid: Some(guid.to_owned()),
            exit_after_bind: true,
            auto_close_ms: Some(30_000),
            ..Default::default()
        };
        let mut app = App::new(make_opts("1010253")).expect("App::new");
        assert_eq!(app.run_loop(), None);
        app.test_set_quick_root(&quick_root);
        app.form.set_text("$INAME", "Quick Saved Product");
        app.test_click("$DEFCANCEL");
        let quick_file = quick_root.join("Temp").join("products.quick");
        assert!(
            quick_file.is_file(),
            "DEFSAVE on $DEFCANCEL writes products.quick"
        );

        let mut app2 = App::new(make_opts("1010253")).expect("second App::new");
        app2.test_set_quick_root(&quick_root);
        assert_eq!(app2.run_loop(), None);
        assert_eq!(app2.form.text("$INAME"), "Quick Saved Product");
        assert!(
            !quick_file.exists(),
            "startup DEFLOAD consumes the quick file"
        );

        // A quick file saved for another object GUID is consumed but not
        // applied to a different asset (LOADOBJECT stale-quick semantics).
        app.save_quick_state();
        assert!(quick_file.is_file());
        let mut app3 = App::new(make_opts("1010254")).expect("third App::new");
        app3.test_set_quick_root(&quick_root);
        assert_eq!(app3.run_loop(), None);
        assert_eq!(app3.form.text("$INAME"), "Clothes");
        assert!(!quick_file.exists());
    }
}
