//! Drop-down lists.

use super::*;

impl NativeForm {
    pub fn combo_set_items(&self, var: &str, items: &[String], selected: Option<usize>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            SendMessageW(hwnd, 0x014B /* CB_RESETCONTENT */, 0, 0);
            for item in items {
                let buffer = wide(item);
                SendMessageW(
                    hwnd,
                    0x0143, /* CB_ADDSTRING */
                    0,
                    buffer.as_ptr() as isize,
                );
            }
            SendMessageW(
                hwnd,
                0x014E, /* CB_SETCURSEL */
                selected.unwrap_or(usize::MAX),
                0,
            );
        }
    }

    pub fn combo_selected(&self, var: &str) -> Option<usize> {
        let hwnd = self.hwnd_by_var(var)?;
        let index = unsafe {
            SendMessageW(hwnd, 0x0147 /* CB_GETCURSEL */, 0, 0)
        };
        if index < 0 {
            None
        } else {
            Some(index as usize)
        }
    }

    /// Show no combo item (`CB_SETCURSEL` with -1).
    pub fn combo_clear_selection(&self, var: &str) {
        self.combo_select(var, usize::MAX);
    }

    /// Select `row`, or show a value the list of `known` rows does not have as a row of its own
    /// behind them. The original adds that row but keeps the selection of the object before.
    pub fn combo_show_value(&self, var: &str, known: usize, row: usize, own: Option<&str>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            // CB_GETCOUNT, CB_DELETESTRING: the own row of the object before.
            while SendMessageW(hwnd, 0x0146, 0, 0) > known as isize {
                SendMessageW(hwnd, 0x0144, known, 0);
            }
            if let Some(own) = own {
                SendMessageW(
                    hwnd,
                    0x0143, /* CB_ADDSTRING */
                    0,
                    wide(own).as_ptr() as isize,
                );
            }
        }
        self.combo_select(var, if own.is_some() { known } else { row });
    }

    pub fn combo_select(&self, var: &str, index: usize) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, 0x014E /* CB_SETCURSEL */, index, 0);
            }
        }
    }

    /// The inner `ComboBox` child that `ComboBoxEx32` creates automatically.
    ///
    /// `_GUICtrlComboBoxEx_*` wraps the same ComboBox item APIs (`CB_*`), so
    /// the port sends those messages to the inner combo exactly like the
    /// AutoIt UDF does.
    pub(super) fn comboex_inner(&self, var: &str) -> Option<HWND> {
        let hwnd = self.hwnd_by_var(var)?;
        let child = unsafe {
            GetWindow(hwnd, 5 /* GW_CHILD */)
        };
        if child.is_null() { None } else { Some(child) }
    }

    /// `_GUICtrlComboBoxEx_AddString` (text-only item; item parameters such as
    /// the projectile GUID are tracked by the owning editor).
    ///
    /// Inserts a real ComboBoxEx item with `CBEM_INSERTITEMW` on the
    /// `ComboBoxEx32` window. Sending `CB_ADDSTRING` to the *inner* ComboBox
    /// desynchronises the ComboBoxEx and corrupts the heap when the control is
    /// destroyed (reproduced with the Vehicle editor, `STATUS_HEAP_CORRUPTION`);
    /// reads/selection (`CB_GETCURSEL`/`CB_SETCURSEL` on the inner combo) stay
    /// in sync because the inner combo shares the item list.
    pub fn comboex_add_string(&self, var: &str, text: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let mut buffer = wide(text);
        unsafe {
            let mut item: COMBOBOXEXITEMW = std::mem::zeroed();
            item.mask = 0x0001 /* CBEIF_TEXT */;
            item.iItem = -1; // append
            item.pszText = buffer.as_mut_ptr();
            item.cchTextMax = buffer.len() as i32;
            SendMessageW(
                hwnd,
                CBEM_INSERTITEMW,
                0,
                &mut item as *mut COMBOBOXEXITEMW as isize,
            );
        }
    }

    /// `_GUICtrlComboBoxEx_ResetContent` + add all strings (`CBEM_DELETEITEM`
    /// is `CB_DELETESTRING` sent to the ComboBoxEx window).
    pub fn comboex_set_items(&self, var: &str, items: &[String], selected: Option<usize>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            while SendMessageW(hwnd, 0x0144 /* CB_DELETESTRING */, 0, 0) >= 0 {}
        }
        for item in items {
            self.comboex_add_string(var, item);
        }
        if let Some(index) = selected {
            self.comboex_select(var, index);
        }
    }

    /// `_GUICtrlComboBoxEx_GetCurSel` (None when nothing is selected).
    pub fn comboex_selected(&self, var: &str) -> Option<usize> {
        let combo = self.comboex_inner(var)?;
        let index = unsafe {
            SendMessageW(combo, 0x0147 /* CB_GETCURSEL */, 0, 0)
        };
        if index < 0 {
            None
        } else {
            Some(index as usize)
        }
    }

    /// `_GUICtrlComboBoxEx_SetCurSel`.
    pub fn comboex_select(&self, var: &str, index: usize) {
        if let Some(combo) = self.comboex_inner(var) {
            unsafe {
                SendMessageW(combo, 0x014E /* CB_SETCURSEL */, index, 0);
            }
        }
    }

    /// Clear the selection (`CB_SETCURSEL` with `-1`, the state of a ComboBox
    /// for which no `ProjectileAsset` was loaded).
    pub fn comboex_clear_selection(&self, var: &str) {
        if let Some(combo) = self.comboex_inner(var) {
            unsafe {
                SendMessageW(combo, 0x014E /* CB_SETCURSEL */, usize::MAX, 0);
            }
        }
    }

    /// `_GUICtrlComboBoxEx_GetCount`.
    pub fn comboex_count(&self, var: &str) -> usize {
        match self.comboex_inner(var) {
            Some(combo) => {
                let count = unsafe {
                    SendMessageW(combo, 0x0146 /* CB_GETCOUNT */, 0, 0)
                };
                count.max(0) as usize
            }
            None => 0,
        }
    }
}
