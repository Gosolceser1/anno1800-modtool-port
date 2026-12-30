//! `QUICKLOAD` for the editors, with canned answers for tests.

use windows_sys::Win32::Foundation::HWND;

use crate::data::texts::GameTexts;
use crate::program::resources::Resources;
use crate::ui::form::Lang;
use crate::ui::native::NativeForm;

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
    loaded: Option<&crate::data::loader::LoadedCatalog>,
    texts: &GameTexts,
    request: &crate::windows::quickload::QuickRequest<'_>,
) -> Vec<String> {
    if let Some(guids) = seam.picked.take() {
        return guids
            .split(';')
            .filter(|guid| !guid.is_empty())
            .map(|guid| guid.rsplit("->").next().unwrap_or(guid).to_owned())
            .collect();
    }
    let icons = crate::editors::object_icon::IconContext {
        loaded,
        resources,
        texts,
        lang,
    };
    crate::windows::quickload::quick_load(parent, &icons, request)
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
