//! Lists: rows, columns, colours, pictures and check boxes.

use super::*;

/// Per-ListView row background colours (RGB `0x00RRGGBB`, converted to
/// `COLORREF` when painted). A ListView sends `NM_CUSTOMDRAW` to its parent
/// form via `WM_NOTIFY`, so the parent's window procedure answers it from
/// this map; each entry remembers its owning form and is dropped when the
/// ListView or the form is destroyed.
pub(super) struct ListViewColorState {
    pub(super) form: isize,
    pub(super) rows: HashMap<usize, u32>,
}

/// Per-ListView small-image-list state for row icons: the `HIMAGELIST`
/// attached as `LVSIL_SMALL`, its square icon size and the cache of loaded
/// resource files (`lower-case file name -> image index`). Image lists are
/// created on demand by `listview_enable_icons`/`listview_enable_icon_images`
/// /`listview_set_item_icon`/`listview_add_item_icon_rgba` and destroyed when
/// the control or its owning form is destroyed. File-based and raw RGBA adds
/// (`listview_add_item_icon_rgba` / `listview_set_item_icon_rgba`) append to
/// the same `ImageList`, so their indices share one namespace.
pub(super) struct ListViewIconState {
    pub(super) form: isize,
    pub(super) image_list: HIMAGELIST,
    pub(super) size: u32,
    pub(super) files: HashMap<String, i32>,
}

/// Adds a picture to an icon list and returns its number there.
pub(super) fn add_list_icon(list: HIMAGELIST, image: &RgbaImage, size: u32) -> Option<i32> {
    let icon = Picture::new(&pictures::resized(image, size, size))?;
    let index = unsafe { ImageList_Add(list, icon.handle(), std::ptr::null_mut()) };
    (index >= 0).then_some(index)
}

/// Set (or clear with `image < 0`) the `iImage` of one ListView row via
/// `LVM_SETITEMW` (`LVIF_IMAGE` only; text/state untouched).
pub(super) fn set_listview_item_image(hwnd: HWND, row: usize, image: i32) -> bool {
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.mask = LVIF_IMAGE;
    item.iItem = row as i32;
    item.iSubItem = 0;
    item.iImage = image;
    unsafe { SendMessageW(hwnd, LVM_SETITEMW, 0, &item as *const LVITEMW as isize) != 0 }
}

/// Whether one ListView currently has a small image list created by this
/// runtime (`LVSIL_SMALL`).
pub(super) fn listview_has_icon_list(hwnd: HWND) -> bool {
    LISTVIEW_ICONS.with(|icons| {
        icons
            .borrow()
            .get(&(hwnd as isize))
            .is_some_and(|state| state.image_list != 0)
    })
}

/// Destroy one ListView icon state (detaching `LVSIL_SMALL` first when the
/// control is still alive).
pub(super) unsafe fn destroy_listview_icon_state(
    hwnd: HWND,
    state: Option<ListViewIconState>,
    detach: bool,
) {
    if let Some(state) = state {
        if state.image_list != 0 {
            unsafe {
                if detach && !hwnd.is_null() && IsWindow(hwnd) != 0 {
                    SendMessageW(hwnd, LVM_SETIMAGELIST, LVSIL_SMALL as usize, 0);
                }
                ImageList_Destroy(state.image_list);
            }
        }
    }
}

/// Remove and destroy the small image list of one ListView control.
pub(super) fn drop_listview_icon_list(hwnd: HWND, detach: bool) {
    let state = LISTVIEW_ICONS.with(|icons| icons.borrow_mut().remove(&(hwnd as isize)));
    unsafe {
        destroy_listview_icon_state(hwnd, state, detach);
    }
}

/// Drop all ListView icon image lists owned by one form (called from the
/// parent form's `WM_DESTROY`; each ListView subclass cleans up its own entry
/// on `WM_NCDESTROY` when a control is destroyed individually).
pub(super) fn clear_listview_icons_for_form(form: isize) {
    let removed: Vec<(isize, ListViewIconState)> = LISTVIEW_ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        let keys: Vec<isize> = icons
            .iter()
            .filter(|(_, state)| state.form == form)
            .map(|(key, _)| *key)
            .collect();
        keys.into_iter()
            .filter_map(|key| icons.remove(&key).map(|state| (key, state)))
            .collect()
    });
    for (key, state) in removed {
        unsafe {
            destroy_listview_icon_state(key as HWND, Some(state), true);
        }
    }
}

/// Drop all row-colour state of one ListView control.
pub(super) fn clear_listview_colors(hwnd: HWND) {
    LISTVIEW_COLORS.with(|colors| {
        colors.borrow_mut().remove(&(hwnd as isize));
    });
}

/// Re-index stored row colours after `removed` rows were deleted from a
/// ListView (rows at or below a removed index shift up).
pub(super) fn remove_listview_rows(hwnd: HWND, removed: &[usize]) {
    if removed.is_empty() {
        return;
    }
    LISTVIEW_COLORS.with(|colors| {
        let mut colors = colors.borrow_mut();
        let key = hwnd as isize;
        let Some(state) = colors.get_mut(&key) else {
            return;
        };
        let mut shifted = HashMap::with_capacity(state.rows.len());
        for (&row, &rgb) in &state.rows {
            if removed.contains(&row) {
                continue;
            }
            let before = removed.iter().filter(|&&gone| gone < row).count();
            shifted.insert(row - before, rgb);
        }
        state.rows = shifted;
        if state.rows.is_empty() {
            colors.remove(&key);
        }
    });
}

/// Row colours stay with their rows when a list that sorts itself puts a new
/// row between them.
pub(super) fn insert_listview_row(hwnd: HWND, row: usize) {
    LISTVIEW_COLORS.with(|colors| {
        if let Some(state) = colors.borrow_mut().get_mut(&(hwnd as isize)) {
            state.rows = std::mem::take(&mut state.rows)
                .into_iter()
                .map(|(index, rgb)| (index + usize::from(index >= row), rgb))
                .collect();
        }
    });
}

/// The width `GUICtrlCreateListView` gives a column (measured).
unsafe fn header_width(list: HWND, title: &[u16]) -> i32 {
    if title.len() <= 1 {
        return 0;
    }
    let text = unsafe { SendMessageW(list, LVM_GETSTRINGWIDTHW, 0, title.as_ptr() as isize) };
    (text as i32 + 25).min(150)
}

/// `GUICtrlCreateListViewItem` widens every column but the first to its text,
/// up to 150 pixels.
unsafe fn widen_column(list: HWND, column: usize, text: &[u16]) {
    unsafe {
        let text = SendMessageW(list, LVM_GETSTRINGWIDTHW, 0, text.as_ptr() as isize);
        let needed = (text + 12).min(150);
        if needed > SendMessageW(list, LVM_GETCOLUMNWIDTH, column, 0) {
            SendMessageW(list, LVM_SETCOLUMNWIDTH, column, needed);
        }
    }
}

impl NativeForm {
    pub(super) fn setup_listview(&self, spec: &ControlSpec, control: HWND) {
        unsafe {
            let ext = listview_exstyle(spec);
            SendMessageW(control, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, ext as isize);
            // Columns from the '|'-separated AutoIt text argument.
            for (column, label) in spec.text(self.lang).split('|').enumerate() {
                let mut text = wide(label);
                let mut item: LVCOLUMNW = std::mem::zeroed();
                item.mask = LVCF_TEXT | LVCF_WIDTH;
                item.cx = header_width(control, &text);
                item.pszText = text.as_mut_ptr();
                SendMessageW(
                    control,
                    LVM_INSERTCOLUMNW,
                    column,
                    &item as *const LVCOLUMNW as isize,
                );
            }
            // Column widths set after creation by the original editor:
            //   CREATEPRODUCTGUI 57720:     $LPRODUCTLISTS  col 0 = 320
            //   FARM_EDITOR 71808 / FACTORY7_EDITOR 72309:
            //                                $LTARGETLIST    col 0 = 290
            //   BUILDMENUCOLUMNCORRECT 62948-62954:
            //                                $LBUILDMENULIST  = 120,62,132,84,70,0,80
            let widths: &[i32] = match spec.var {
                // CREATEITEMGUI 61938-62133, 62587-62598.
                "$LREPLACE" => &[138, 138, 60, 60],
                "$LGUILDHOUSEACTIONS" => &[148, 48, 48],
                "$LCRAFTITEMS" => &[144, 56],
                "$LPASSIVELIST" => &[120, 80],
                "$LRESIDENTBONUS" => &[160, 48, 48],
                "$LNEEDBONUS" => &[230, 80, 100],
                "$LTARGETLIST" if spec.function == "CREATEITEMGUI" => &[262],
                "$LORIGINSLIST" => &[262],
                "$LSKINS" => &[180],                   // 61786
                "$LTRADERLIST" => &[300, 84, 84],      // 69035-69037
                "$LTRIGGERLIST" => &[260, 84],         // 69043-69044
                "$QPICKLIST1" => &[192, 84, 100, 100], // 46553
                "$LNEWMENUS" => &[200, 100],           // 75781, 76246
                "$LPRODUCTLISTS" => &[320, 50, 44],
                "$LTARGETLIST" => &[290, 50],
                "$LBUILDMENULIST" => &[120, 62, 132, 84, 70, 0, 80],
                _ => &[],
            };
            for (column, width) in widths.iter().enumerate() {
                SendMessageW(control, LVM_SETCOLUMNWIDTH, column, *width as isize);
            }
            if spec.bg >= 0 {
                let color = rgb_to_colorref(spec.bg as u32);
                SendMessageW(control, LVM_SETBKCOLOR, 0, color as isize);
                SendMessageW(control, LVM_SETTEXTBKCOLOR, 0, color as isize);
            }
            if spec.var == "$PRODPOP_LRESIDENTSLIST" {
                SendMessageW(
                    control,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    0,
                    0x20, /* FULLROWSELECT */
                );
            }
            // Subclass for row-colour state cleanup on WM_NCDESTROY; all
            // messages are forwarded unchanged to the original ListView proc.
            let old = SetWindowLongPtrW(control, GWLP_WNDPROC, listview_proc as *const () as isize);
            LISTVIEW_PROCS.with(|procs| {
                procs.borrow_mut().insert(control as isize, old);
            });
            list_order::register(control, spec.var);
        }
    }

    pub fn listview_set_columns(&self, var: &str, columns: &[(&str, i32)]) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            SendMessageW(hwnd, LVM_DELETEALLITEMS, 0, 0);
            list_order::reset(hwnd);
            clear_listview_colors(hwnd);
            // Remove existing columns by resetting: delete columns is not
            // required for the forms in this round (columns are set once).
            for (index, (label, width)) in columns.iter().enumerate() {
                let mut text = wide(label);
                let mut item: LVCOLUMNW = std::mem::zeroed();
                item.mask = LVCF_TEXT | LVCF_WIDTH;
                item.cx = *width;
                item.pszText = text.as_mut_ptr();
                SendMessageW(
                    hwnd,
                    LVM_INSERTCOLUMNW,
                    index,
                    &item as *const LVCOLUMNW as isize,
                );
            }
        }
    }

    pub fn listview_clear(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, LVM_DELETEALLITEMS, 0, 0);
            }
            list_order::reset(hwnd);
            // Row indices are gone with the items: drop stored row colours.
            clear_listview_colors(hwnd);
        }
    }

    pub fn listview_add_row(&self, var: &str, cells: &[String]) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let mut first = wide(cells.first().map(String::as_str).unwrap_or(""));
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = LVIF_TEXT;
            // A row added while an icon image list is attached starts with
            // iImage = -1 (otherwise ListView would show image 0 until an icon
            // is assigned explicitly).
            if listview_has_icon_list(hwnd) {
                item.mask |= LVIF_IMAGE;
                item.iImage = -1;
            }
            item.iItem = SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) as i32;
            item.iSubItem = 0;
            item.pszText = first.as_mut_ptr();
            let row =
                SendMessageW(hwnd, LVM_INSERTITEMW, 0, &item as *const LVITEMW as isize) as i32;
            if row < 0 {
                return;
            }
            if !list_order::added(hwnd, row as usize) {
                insert_listview_row(hwnd, row as usize);
            }
            for (column, cell) in cells.iter().enumerate().skip(1) {
                let mut text = wide(cell);
                let mut sub: LVITEMW = std::mem::zeroed();
                sub.iSubItem = column as i32;
                sub.pszText = text.as_mut_ptr();
                sub.mask = LVIF_TEXT;
                SendMessageW(
                    hwnd,
                    LVM_SETITEMTEXTW,
                    row as usize,
                    &sub as *const LVITEMW as isize,
                );
                if !cell.is_empty() {
                    widen_column(hwnd, column, &text);
                }
            }
        }
    }

    pub fn listview_count(&self, var: &str) -> usize {
        match self.hwnd_by_var(var) {
            Some(hwnd) => unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) as usize },
            None => 0,
        }
    }

    pub fn listview_selected(&self, var: &str) -> Option<usize> {
        let hwnd = self.hwnd_by_var(var)?;
        let index =
            unsafe { SendMessageW(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
        (index >= 0).then(|| list_order::row_at(hwnd, index as usize))
    }

    /// No row is selected afterwards.
    pub fn listview_deselect(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            // Clear every item's selected/focused/cut state individually:
            // `LVM_SETITEMSTATE(-1, NULL)` is ignored by some versions of the
            // common control, which left the previous row selected alongside
            // the new one (so `listview_selected` kept returning the old row).
            let count = SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0).max(0) as usize;
            let mut clear: LVITEMW = std::mem::zeroed();
            clear.stateMask = 0x0002 /* LVIS_SELECTED */
                | 0x0001 /* LVIS_FOCUSED */
                | 0x0008 /* LVIS_CUT */;
            clear.state = 0;
            for item_index in 0..count {
                SendMessageW(
                    hwnd,
                    LVM_SETITEMSTATE,
                    item_index,
                    &clear as *const LVITEMW as isize,
                );
            }
        }
    }

    pub fn listview_select(&self, var: &str, index: usize) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        self.listview_deselect(var);
        unsafe {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0x0002 /* LVIS_SELECTED */ | 0x0001 /* LVIS_FOCUSED */;
            item.state = 0x0002 | 0x0001;
            let index = list_order::position(hwnd, index);
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                index,
                &item as *const LVITEMW as isize,
            );
            SendMessageW(hwnd, LVM_ENSUREVISIBLE, index, 0);
        }
    }

    pub fn listview_delete_selected(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let removed = self.listview_selected_rows(var);
        loop {
            let index =
                unsafe { SendMessageW(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
            if index < 0 {
                break;
            }
            unsafe {
                SendMessageW(hwnd, LVM_DELETEITEM, index as usize, 0);
            }
        }
        // Keep stored row colours attached to the rows that remain.
        remove_listview_rows(hwnd, &removed);
        list_order::removed(hwnd, &removed);
    }

    /// `_GUICtrlListView_DeleteItem`.
    pub fn listview_delete_row(&self, var: &str, row: usize) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, LVM_DELETEITEM, list_order::position(hwnd, row), 0);
            }
            remove_listview_rows(hwnd, &[row]);
            list_order::removed(hwnd, &[row]);
        }
    }

    /// Read the text of a ListView cell (`_GUICtrlListView_GetItemText`),
    /// used by the application for GUID/Pos/list columns.
    pub fn listview_cell(&self, var: &str, row: usize, column: usize) -> String {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return String::new();
        };
        unsafe {
            let mut buffer = vec![0u16; 512];
            let mut item: LVITEMW = std::mem::zeroed();
            item.iSubItem = column as i32;
            item.pszText = buffer.as_mut_ptr();
            item.cchTextMax = buffer.len() as i32;
            let len = SendMessageW(
                hwnd,
                0x1073, /* LVM_GETITEMTEXTW */
                list_order::position(hwnd, row),
                &mut item as *mut LVITEMW as isize,
            );
            String::from_utf16_lossy(&buffer[..len.max(0) as usize])
        }
    }

    /// All rows of a ListView (`_GUICtrlListView_GetItemTextArray`).
    pub fn listview_cells(&self, var: &str, row: usize, columns: usize) -> Vec<String> {
        (0..columns)
            .map(|column| self.listview_cell(var, row, column))
            .collect()
    }

    /// `_GUICtrlListView_SetItemText($lv, $row, $text, $column)`.
    pub fn listview_set_cell(&self, var: &str, row: usize, column: usize, text: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let mut buffer = wide(text);
            let mut item: LVITEMW = std::mem::zeroed();
            item.iSubItem = column as i32;
            item.pszText = buffer.as_mut_ptr();
            item.mask = LVIF_TEXT;
            SendMessageW(
                hwnd,
                LVM_SETITEMTEXTW,
                list_order::position(hwnd, row),
                &item as *const LVITEMW as isize,
            );
        }
    }

    /// Enable `LVS_EX_CHECKBOXES` on a ListView (in addition to
    /// `LVS_EX_FULLROWSELECT`), e.g. for the `QUICKCHOICE` dialog.
    pub fn listview_enable_checkboxes(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(
                    hwnd,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    0,
                    (0x20 /* LVS_EX_FULLROWSELECT */ | 0x4/* LVS_EX_CHECKBOXES */) as isize,
                );
            }
        }
    }

    /// `_GUICtrlListView_GetItemChecked` (state image index 2 = checked).
    pub fn listview_is_checked(&self, var: &str, row: usize) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        let row = list_order::position(hwnd, row);
        let state = unsafe {
            SendMessageW(hwnd, 0x102C /* LVM_GETITEMSTATE */, row, 0xF000)
        };
        (state >> 12) == 2
    }

    /// `_GUICtrlListView_SetItemChecked`.
    pub fn listview_set_checked(&self, var: &str, row: usize, checked: bool) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0xF000; // LVIS_STATEIMAGEMASK
            item.state = if checked { 2 << 12 } else { 1 << 12 };
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                list_order::position(hwnd, row),
                &item as *const LVITEMW as isize,
            );
        }
    }

    /// All rows with `LVIS_SELECTED` set, in ascending order.
    pub fn listview_selected_rows(&self, var: &str) -> Vec<usize> {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        let mut start = usize::MAX; // -1: first matching item
        loop {
            let next =
                unsafe { SendMessageW(hwnd, LVM_GETNEXTITEM, start, LVNI_SELECTED as isize) };
            if next < 0 {
                break;
            }
            rows.push(list_order::row_at(hwnd, next as usize));
            start = next as usize;
        }
        rows.sort_unstable();
        rows
    }

    /// The row under the mouse pointer (`_GUICtrlListView_HitTest`).
    pub(crate) fn listview_row_at_mouse(&self, var: &str) -> Option<usize> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
        use windows_sys::Win32::UI::Controls::{LVHITTESTINFO, LVM_HITTEST};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, WindowFromPoint};
        let hwnd = self.hwnd_by_var(var)?;
        let mut hit: LVHITTESTINFO = unsafe { std::mem::zeroed() };
        let mut point = POINT { x: 0, y: 0 };
        let row = unsafe {
            if GetCursorPos(&mut point) == 0 || WindowFromPoint(point) != hwnd {
                return None;
            }
            ScreenToClient(hwnd, &mut point);
            hit.pt = point;
            SendMessageW(
                hwnd,
                LVM_HITTEST,
                0,
                &mut hit as *mut LVHITTESTINFO as isize,
            )
        };
        (row >= 0).then(|| list_order::row_at(hwnd, row as usize))
    }

    /// `_GUICtrlListView_SetColumnWidth($lv, $column, $width)`.
    pub fn listview_column_width(&self, var: &str, column: usize) -> i32 {
        self.hwnd_by_var(var).map_or(0, |hwnd| unsafe {
            SendMessageW(hwnd, 0x101D /* LVM_GETCOLUMNWIDTH */, column, 0) as i32
        })
    }

    pub fn listview_set_column_width(&self, var: &str, column: usize, width: i32) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(
                    hwnd,
                    0x101E, /* LVM_SETCOLUMNWIDTH */
                    column,
                    width as isize,
                );
            }
        }
    }

    /// Paint one ListView row (report view) with a background colour.
    ///
    /// `rgb` uses the same `0x00RRGGBB` RGB convention as `ControlSpec::bg`
    /// and [`Self::set_bk_color_var`] (upper bits are ignored); it is
    /// converted to a GDI `COLORREF` internally. The parent form answers the
    /// ListView's `NM_CUSTOMDRAW`: `CDDS_PREPAINT` returns
    /// `CDRF_NOTIFYITEMDRAW`, `CDDS_ITEMPREPAINT` sets `clrTextBk` for a
    /// coloured row and returns `CDRF_NEWFONT`; uncoloured rows (and
    /// ListViews with no colours) keep `CDRF_DODEFAULT`.
    ///
    /// Pass `u32::MAX` to clear the colour of just this row (equivalent to
    /// [`Self::listview_clear_row_color`]). Stored colours are dropped by
    /// [`Self::listview_clear`]/[`Self::listview_set_columns`], re-indexed by
    /// [`Self::listview_delete_selected`], and released when the ListView or
    /// its form is destroyed.
    pub fn listview_set_row_color(&self, var: &str, row: usize, rgb: u32) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        if rgb == u32::MAX {
            self.listview_clear_row_color(var, row);
            return;
        }
        let key = hwnd as isize;
        let form = self.hwnd as isize;
        LISTVIEW_COLORS.with(|colors| {
            let mut colors = colors.borrow_mut();
            let state = colors.entry(key).or_insert_with(|| ListViewColorState {
                form,
                rows: HashMap::new(),
            });
            state.form = form;
            state.rows.insert(row, rgb & 0x00FF_FFFF);
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Draw the rows with one of `values` in `column` bold and dark blue.
    pub fn listview_strong_rows(&self, var: &str, column: usize, values: HashSet<String>) {
        if let Some(list) = self.hwnd_by_var(var) {
            strong_rows::set(list, column, values);
            unsafe {
                InvalidateRect(list, std::ptr::null(), 0);
            }
        }
    }

    /// Clear the stored background colour of one ListView row (the row is
    /// drawn with the default background again).
    pub fn listview_clear_row_color(&self, var: &str, row: usize) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let key = hwnd as isize;
        LISTVIEW_COLORS.with(|colors| {
            let mut colors = colors.borrow_mut();
            if let Some(state) = colors.get_mut(&key) {
                state.rows.remove(&row);
                if state.rows.is_empty() {
                    colors.remove(&key);
                }
            }
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Remove every stored row colour of a ListView.
    pub fn listview_clear_row_colors(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        clear_listview_colors(hwnd);
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// The stored RGB (`0x00RRGGBB`) background colour of a ListView row, if
    /// one was set with [`Self::listview_set_row_color`].
    pub fn listview_row_color(&self, var: &str, row: usize) -> Option<u32> {
        let hwnd = self.hwnd_by_var(var)?;
        LISTVIEW_COLORS.with(|colors| {
            colors
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| state.rows.get(&row).copied())
        })
    }

    /// Enable the `LVSIL_SMALL` image list used for per-row ListView icons.
    ///
    /// Creates an image list of `size`
    /// and attaches it with `LVM_SETIMAGELIST`. `size` is clamped to `8..=64`;
    /// when [`Self::listview_set_item_icon`] auto-enables icons it uses **16**
    /// (the size of the shipped `lv_mod.bmp`/`lv_package.bmp` list icons).
    /// Existing rows are reset to `iImage = -1` so they stay blank until an
    /// icon is assigned (otherwise ListView would show image 0 on every row
    /// once the first image is added).
    ///
    /// Calling it again with the same size is a no-op; a different size
    /// recreates the image list (rows are reset and the file cache is
    /// cleared). Returns `false` when the control is missing or
    /// `ImageList_Create` fails.
    pub fn listview_enable_icons(&self, var: &str, size: u32) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        if spec.kind != Kind::ListView {
            return false;
        }
        let size = size.clamp(8, 64);
        let key = hwnd as isize;
        let same = LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&key)
                .is_some_and(|state| state.size == size && state.image_list != 0)
        });
        if same {
            return true;
        }
        // Object lists share a list of 24 bits (43258), AutoIt makes its own
        // one of 32 bits for `GUICtrlSetImage`: selected rows look different.
        let kind = if size == 32 {
            ILC_COLOR24
        } else {
            ILC_COLOR32 | ILC_MASK
        };
        let image_list = unsafe { ImageList_Create(size as i32, size as i32, kind, 0, 4) };
        if image_list == 0 {
            return false;
        }
        let form = self.hwnd as isize;
        let old_state = LISTVIEW_ICONS.with(|icons| icons.borrow_mut().remove(&key));
        unsafe {
            // Attach the new image list (the previous handle is returned).
            let _previous = SendMessageW(hwnd, LVM_SETIMAGELIST, LVSIL_SMALL as usize, image_list);
        }
        if let Some(old) = old_state {
            if old.image_list != 0 && old.image_list != image_list {
                unsafe {
                    ImageList_Destroy(old.image_list);
                }
            }
        }
        // Keep existing rows blank until icons are assigned explicitly.
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        for row in 0..row_count {
            let _ = set_listview_item_image(hwnd, row, -1);
        }
        LISTVIEW_ICONS.with(|icons| {
            icons.borrow_mut().insert(
                key,
                ListViewIconState {
                    form,
                    image_list,
                    size,
                    files: HashMap::new(),
                },
            );
        });
        true
    }

    /// Alias of [`Self::listview_enable_icons`] for the raw RGBA ImageList
    /// plumbing (`ADDTOIMAGELIST` 43185–43200 / `_CREATEIMAGELIST` 43201–43255): creates
    /// the shared `LVSIL_SMALL` 32bpp `HIMAGELIST` at `size×size` (clamped
    /// `8..=64`, default auto-enable size 16) used by both the file-based and
    /// RGBA icon APIs. Same size is a no-op; a different size recreates the
    /// list (rows reset to blank, file cache cleared). Returns `false` for
    /// unknown/inactive vars, non-ListView controls or `ImageList_Create`
    /// failure.
    pub fn listview_enable_icon_images(&self, var: &str, size: u32) -> bool {
        self.listview_enable_icons(var, size)
    }

    /// Add one raw RGBA icon image to the ListView's shared `LVSIL_SMALL`
    /// image list and return its new image index (`ADDTOIMAGELIST` style
    /// caching for callers: cache `GUID -> index` and reuse it with
    /// [`Self::listview_set_item_icon_index`]).
    ///
    /// The image is scaled to the enabled square icon size with a Triangle
    /// filter, uploaded as a 32-bit top-down BGRA DIB with straight alpha and
    /// added through `ImageList_Add` (the temporary DIB is deleted; the image
    /// list copies the pixels). File-based [`Self::listview_set_item_icon`]
    /// and raw adds share the same `ImageList`, so indices continue from each
    /// other. Unlike [`Self::listview_set_item_icon`] (which auto-enables
    /// 16×16 on first use), this returns `None` for an unknown/inactive var,
    /// a non-ListView control, invalid image dimensions (`0` or `> 8192`), a
    /// failed `ImageList_Add`, or a failed 16×16 auto-enable; on success the
    /// image list is enabled (16×16) if it was not yet attached.
    pub fn listview_add_item_icon_rgba(&self, var: &str, image: &RgbaImage) -> Option<i32> {
        let (spec, hwnd) = self.active_control(var)?;
        if spec.kind != Kind::ListView {
            return None;
        }
        if !listview_has_icon_list(hwnd) && !self.listview_enable_icons(var, 16) {
            return None;
        }
        let key = hwnd as isize;
        let (image_list, size) = LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&key)
                .map(|state| (state.image_list, state.size))
        })?;
        add_list_icon(image_list, image, size)
    }

    /// Assign a raw RGBA icon to one ListView row: adds the image with
    /// [`Self::listview_add_item_icon_rgba`] (auto-enabling 16×16 icons when
    /// needed) and sets the row's `iImage` to the returned index. Only
    /// `LVIF_IMAGE` is written, so cell text, check state and selection are
    /// preserved. Returns `false` for invalid control/row/image.
    pub fn listview_set_item_icon_rgba(&self, var: &str, row: usize, image: &RgbaImage) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        if spec.kind != Kind::ListView {
            return false;
        }
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= row_count {
            return false;
        }
        let Some(index) = self.listview_add_item_icon_rgba(var, image) else {
            return false;
        };
        self.listview_set_item_icon_index(var, row, index)
    }

    /// Assign an existing small-image-list index (as returned by
    /// [`Self::listview_add_item_icon_rgba`] or shared with a file-based icon)
    /// to one ListView row without adding a new image (`iImage` only via
    /// `LVM_SETITEMW`). Returns `false` for an
    /// unknown/inactive control, a non-ListView, an invalid row, a negative
    /// index, or an index not present in the attached image list (including
    /// when icons are not enabled).
    pub fn listview_set_item_icon_index(&self, var: &str, row: usize, index: i32) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        if spec.kind != Kind::ListView || index < 0 {
            return false;
        }
        let key = hwnd as isize;
        let image_list = match LISTVIEW_ICONS
            .with(|icons| icons.borrow().get(&key).map(|state| state.image_list))
        {
            Some(image_list) if image_list != 0 => image_list,
            _ => return false,
        };
        let image_count = unsafe { ImageList_GetImageCount(image_list) };
        if image_count < 0 || index >= image_count {
            return false;
        }
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= row_count {
            return false;
        }
        if !set_listview_item_image(hwnd, list_order::position(hwnd, row), index) {
            return false;
        }
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        true
    }

    /// Assign a small icon to one ListView row.
    ///
    /// `file` is a resource file name
    /// resolved through [`Resources::res_file`] (BMP/PNG/JPEG decoded with
    /// the `image` crate, like [`Self::set_image`]); the image is scaled to
    /// the control's square icon size (16×16 by default, or the `size` passed
    /// to [`Self::listview_enable_icons`]) as a 32-bit BGRA DIB with straight
    /// alpha and added with `ImageList_Add`.
    ///
    /// Identical file names (case-insensitive) share one image index per
    /// ListView (`file -> index` cache). Only `LVIF_IMAGE` is written with
    /// `LVM_SETITEMW`, so cell text, check state and selection are preserved.
    /// Returns `false` for an unknown control/row, an unresolvable/undecodable
    /// file or a failed `ImageList_Add`.
    pub fn listview_set_item_icon(
        &self,
        var: &str,
        row: usize,
        file: &str,
        resources: &Resources,
    ) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= row_count {
            return false;
        }
        let name = file.trim();
        if name.is_empty() {
            return false;
        }
        let key = hwnd as isize;
        if !listview_has_icon_list(hwnd) && !self.listview_enable_icons(var, 16) {
            return false;
        }
        let cache_key = name.to_ascii_lowercase();
        let cached = LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&key)
                .and_then(|state| state.files.get(&cache_key).copied())
        });
        let index = match cached {
            Some(index) => index,
            None => {
                let Some(path) = resources.res_file(name) else {
                    return false;
                };
                let Ok(mut image) = crate::windows::icon_ui::decode_image(&path) else {
                    return false;
                };
                pictures::apply_bitmap_alpha(&path, &mut image);
                let index = LISTVIEW_ICONS.with(|icons| {
                    let mut icons = icons.borrow_mut();
                    let state = icons.get_mut(&key)?;
                    let index = add_list_icon(state.image_list, &image, state.size)?;
                    state.files.insert(cache_key, index);
                    Some(index)
                });
                let Some(index) = index else {
                    return false;
                };
                index
            }
        };
        if !set_listview_item_image(hwnd, list_order::position(hwnd, row), index) {
            return false;
        }
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        true
    }

    /// Remove the icon assignment of one ListView row (`iImage = -1`). The
    /// image list and its loaded-file cache stay attached, so later icon
    /// assignments reuse the same indices.
    pub fn listview_clear_item_icon(&self, var: &str, row: usize) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= count {
            return;
        }
        let _ = set_listview_item_image(hwnd, list_order::position(hwnd, row), -1);
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Remove every row icon assignment of a ListView (`iImage = -1` on all
    /// rows); the small image list and file cache stay attached so later icon
    /// assignments keep sharing indices.
    pub fn listview_clear_item_icons(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        for row in 0..count {
            let _ = set_listview_item_image(hwnd, row, -1);
        }
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Current small-image-list index of a ListView row, or `None` when no
    /// small image list is enabled, the row has no icon (`iImage = -1`) or
    /// the control/row is invalid.
    pub fn listview_item_icon(&self, var: &str, row: usize) -> Option<i32> {
        let hwnd = self.hwnd_by_var(var)?;
        if !listview_has_icon_list(hwnd) {
            return None;
        }
        let count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= count {
            return None;
        }
        let mut item: LVITEMW = unsafe { std::mem::zeroed() };
        item.mask = LVIF_IMAGE;
        item.iItem = list_order::position(hwnd, row) as i32;
        item.iSubItem = 0;
        item.iImage = -1;
        let ok = unsafe { SendMessageW(hwnd, LVM_GETITEMW, 0, &mut item as *mut LVITEMW as isize) };
        if ok == 0 {
            return None;
        }
        (item.iImage >= 0).then_some(item.iImage)
    }

    /// Whether a `LVSIL_SMALL` image list created by
    /// [`Self::listview_enable_icons`] is currently attached to the ListView.
    pub fn listview_has_icons(&self, var: &str) -> bool {
        match self.hwnd_by_var(var) {
            Some(hwnd) => listview_has_icon_list(hwnd),
            None => false,
        }
    }

    /// Number of images stored in the ListView's small image list (0 when
    /// icons are not enabled).
    pub fn listview_image_list_count(&self, var: &str) -> usize {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return 0;
        };
        LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| unsafe { ImageList_GetImageCount(state.image_list) }.max(0) as usize)
                .unwrap_or(0)
        })
    }
}
