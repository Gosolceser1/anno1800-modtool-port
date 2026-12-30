//! What the tool windows (MOD Manager, MOD Composer, GUID Manager, Ignore
//! mods, Emergency trigger) have in common: opening above an editor, the
//! message loop, filling lists and dragging their rows.

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetParent, GetSystemMetrics, IsWindow, PostMessageW, SM_SWAPBUTTON,
    SetForegroundWindow, WM_CLOSE, WindowFromPoint,
};

use crate::program::resources::Resources;
use crate::ui::desaturate::ModalDesaturation;
use crate::ui::form::{ControlSpec, Lang};
use crate::ui::native::{CreateOptions, NativeForm, UiEvent, drain_events, pump_messages};

pub const EN_CHANGE: u16 = 0x0300;
pub const NM_CLICK: u32 = -2_i32 as u32;
pub const NM_DBLCLK: u32 = -3_i32 as u32;
pub const LVN_ITEMCHANGED: u32 = -101_i32 as u32;
pub const LVN_BEGINDRAG: u32 = -109_i32 as u32;

pub trait ToolDialog {
    fn form(&self) -> &NativeForm;

    /// Returns `true` once the window is finished.
    fn handle_event(&mut self, event: UiEvent) -> bool;

    /// Called after every round of messages.
    fn idle(&mut self) {}

    /// Blocks the editor while the window is open.
    fn desaturate(&self, parent: HWND, resources: &Resources) -> ModalDesaturation {
        ModalDesaturation::on(parent, resources)
    }
}

/// Create the hidden form `id` in the middle of the editor `parent`.
pub fn create_form(
    id: &str,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Result<NativeForm, String> {
    create_form_with(id, None, parent, lang, resources)
}

/// [`create_form`] with other controls than the ones of the table.
pub fn create_form_with(
    id: &str,
    controls: Option<&'static [ControlSpec]>,
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Result<NativeForm, String> {
    let spec = crate::tables::form(id).ok_or_else(|| format!("form {id} is not defined"))?;
    let options = CreateOptions {
        owner: (!parent.is_null()).then_some(parent),
        hidden: true,
        owner_offset: Some((
            (1600 - spec.window.width) / 2,
            (692 - spec.window.height) / 2,
        )),
        ..CreateOptions::default()
    };
    NativeForm::create(
        &spec.window,
        controls.unwrap_or(spec.controls),
        spec.menus,
        resources,
        lang,
        options,
    )
}

/// Show the window and block `parent` until it is finished. Closing `parent`
/// meanwhile closes the window first.
pub fn run<D: ToolDialog>(dialog: D, parent: HWND, resources: &Resources) -> D {
    let blocked = dialog.desaturate(parent, resources);
    run_blocking(dialog, parent, blocked)
}

/// [`run`] for a parent that is blocked already.
pub fn run_blocking<D: ToolDialog>(mut dialog: D, parent: HWND, blocked: ModalDesaturation) -> D {
    let parent_alive = !parent.is_null() && unsafe { IsWindow(parent) } != 0;
    let _ = drain_events();
    dialog.form().show();
    dialog.form().foreground();
    let window = dialog.form().hwnd as isize;
    #[cfg(test)]
    let opened = std::time::Instant::now();
    let mut parent_close = false;
    let mut done = false;
    while !done && dialog.form().is_alive() && pump_messages(15) {
        for event in drain_events() {
            let event = match event {
                UiEvent::Close { window: closed } if closed == parent as isize => {
                    parent_close = true;
                    UiEvent::Close { window }
                }
                event => event,
            };
            if dialog.handle_event(event) {
                done = true;
                break;
            }
        }
        #[cfg(test)]
        if !done && let Some(event) = crate::test_drive::next_step(dialog.form(), opened) {
            done = dialog.handle_event(event);
        }
        if !done {
            dialog.idle();
        }
    }
    drop(blocked);
    dialog.form().hide();
    if parent_alive {
        unsafe {
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    dialog
}

/// One row of [`fill_list`].
#[derive(Debug, Clone, Default)]
pub struct ListRow {
    pub cells: Vec<String>,
    /// Bitmap in `res`.
    pub icon: Option<&'static str>,
    /// Background colour.
    pub color: Option<u32>,
}

/// Replace the content of a sorted list. The first column identifies a row.
pub fn fill_list(form: &NativeForm, resources: &Resources, var: &str, rows: &[ListRow]) {
    form.listview_clear(var);
    for row in rows {
        form.listview_add_row(var, &row.cells);
    }
    for index in 0..form.listview_count(var) {
        let name = form.listview_cell(var, index, 0);
        let Some(row) = rows.iter().find(|row| row.cells.first() == Some(&name)) else {
            continue;
        };
        if let Some(icon) = row.icon {
            form.listview_set_item_icon(var, index, icon, resources);
        }
        if let Some(color) = row.color {
            form.listview_set_row_color(var, index, color);
        }
    }
}

/// First column of the selected rows.
pub fn selected_names(form: &NativeForm, var: &str) -> Vec<String> {
    form.listview_selected_rows(var)
        .into_iter()
        .map(|row| form.listview_cell(var, row, 0))
        .collect()
}

/// Select the row whose first column is `name`.
pub fn select_name(form: &NativeForm, var: &str, name: &str) -> bool {
    let row = (0..form.listview_count(var))
        .find(|&row| form.listview_cell(var, row, 0).eq_ignore_ascii_case(name));
    if let Some(row) = row {
        form.listview_select(var, row);
    }
    row.is_some()
}

/// Dragging a list row to another control: the original remembers the list
/// (`LVN_BEGINDRAG`) and looks below the mouse when the button is released.
#[derive(Debug, Default)]
pub struct RowDrag {
    source: Option<&'static str>,
}

impl RowDrag {
    pub fn begin(&mut self, list: &'static str) {
        self.source = Some(list);
    }

    /// The dragged list and the control below the mouse, once the button is up.
    pub fn finish(&mut self, form: &NativeForm) -> Option<(&'static str, &'static str)> {
        if self.source.is_none() || primary_button_down() {
            return None;
        }
        let source = self.source.take()?;
        Some((source, var_under_mouse(form)?))
    }
}

fn primary_button_down() -> bool {
    const VK_LBUTTON: i32 = 1;
    const VK_RBUTTON: i32 = 2;
    unsafe {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(button) < 0
    }
}

/// The control below the mouse (`GUIGetCursorInfo[4]`).
pub fn var_under_mouse(form: &NativeForm) -> Option<&'static str> {
    let hwnd = unsafe {
        let mut point = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        WindowFromPoint(point)
    };
    // The header of a list is a window of its own.
    form.var_by_hwnd(hwnd)
        .or_else(|| form.var_by_hwnd(unsafe { GetParent(hwnd) }))
}
