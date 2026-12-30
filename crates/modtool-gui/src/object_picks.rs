//! The pick windows as the editors use them. Tests put a result into
//! [`PickerSeam`] instead of opening the window.

use windows_sys::Win32::Foundation::HWND;

use crate::form::Lang;
use crate::loader::LoadedCatalog;
use crate::native::NativeForm;
use crate::picker_support;
use crate::quickload::{QuickRequest, quick_load};
use crate::resources::Resources;
use crate::texts::GameTexts;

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

/// `QUICKLOAD` with the one-shot test seam: the chosen GUIDs, empty when
/// cancelled.
pub(crate) fn pick_quick(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
    request: &QuickRequest<'_>,
) -> Vec<String> {
    if let Some(guids) = seam.picked.take() {
        return guids
            .split(';')
            .filter(|guid| !guid.is_empty())
            .map(str::to_owned)
            .collect();
    }
    quick_load(parent, lang, resources, loaded, texts, request)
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

/// `GETMODEL` (72576): `QUICKLOAD` for a model, also of objects without an
/// editor.
pub(crate) fn pick_model(
    seam: &mut PickerSeam,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    loaded: Option<&LoadedCatalog>,
    texts: &GameTexts,
) -> Option<String> {
    let request = QuickRequest {
        all_assets: true,
        ..QuickRequest::new("#_lModels", 1)
    };
    pick_quick(seam, parent, lang, resources, loaded, texts, &request).pop()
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
    loaded: Option<&LoadedCatalog>,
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
