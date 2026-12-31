//! Text, state and colours of the controls of a form.

use super::*;

impl NativeForm {
    /// The kind of the control with Win32 id `id` (uses the spec index).
    pub fn kind_by_control_id(&self, id: u32) -> Option<Kind> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.kind)
    }

    /// The control variable (`$BTICON`, ...) for a Win32 control id; ids are
    /// `CONTROL_ID_BASE + spec index` in AutoIt creation order.
    pub fn var_by_control_id(&self, id: u32) -> Option<&'static str> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.var)
    }

    pub fn instance_by_control_id(&self, id: u32) -> Option<&'static str> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.instance)
    }

    /// The Win32 control id for a variable (first active instance).
    pub fn control_id_for_var(&self, var: &str) -> Option<u32> {
        self.specs
            .iter()
            .enumerate()
            .find(|(index, spec)| {
                spec.var == var && self.controls.get(*index).is_some_and(|hwnd| hwnd.is_some())
            })
            .map(|(index, _)| CONTROL_ID_BASE + index as u32)
    }

    /// The AutoIt control variable for a real Win32 child window (reverse of
    /// [`Self::hwnd_by_var`]); used for WM_CONTEXTMENU dispatch.
    pub fn var_by_hwnd(&self, hwnd: HWND) -> Option<&'static str> {
        self.specs.iter().enumerate().find_map(|(index, spec)| {
            if self.controls.get(index).copied().flatten() == Some(hwnd) {
                Some(spec.var)
            } else {
                None
            }
        })
    }

    /// Show/hide, enable/disable and repaint a control by `$VAR` or instance.
    pub fn hwnd_by_var(&self, var: &str) -> Option<HWND> {
        // A variable can occur twice when the source has a conditional pair
        // (`$IGUID` Input if $G_MANUAL_GUID = 1, else Button). Only the active
        // instance has a window; skip inactive slots.
        for (index, spec) in self.specs.iter().enumerate() {
            if spec.var == var {
                if let Some(Some(hwnd)) = self.controls.get(index) {
                    return Some(*hwnd);
                }
            }
        }
        self.hwnd_by_instance(var)
    }

    pub fn hwnd_by_instance(&self, instance: &str) -> Option<HWND> {
        let (index, _) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.instance == instance)?;
        self.controls.get(index).copied().flatten()
    }

    /// `GUICtrlSetData`: in an input the cursor goes behind the text (tried
    /// with AutoIt), so what is typed next is added there and a long text shows
    /// its end. Only the name goes back to its start (`INPUTPOS1` 74800).
    pub fn set_text(&self, var: &str, text: &str) {
        if self.set_first_text(var, text)
            && var != "$INAME"
            && let Some(hwnd) = self.hwnd_by_var(var)
            && hwnd_class_equals(hwnd, "Edit")
        {
            let end = text.encode_utf16().count();
            unsafe { SendMessageW(hwnd, EM_SETSEL, end, end as isize) };
        }
    }

    /// The text that `GUICtrlCreateInput` gets: the cursor stays at the start.
    /// Returns whether the text is new.
    pub fn set_first_text(&self, var: &str, text: &str) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        // Rewriting the same text would raise EN_CHANGE again, and the
        // change handlers write their values back: an endless loop.
        if unsafe { window_text(hwnd) } == text {
            return false;
        }
        let buffer = wide(text);
        unsafe { SendMessageW(hwnd, WM_SETTEXT, 0, buffer.as_ptr() as isize) };
        true
    }

    /// Draw a changed control now, before the next message is handled.
    pub fn repaint(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                windows_sys::Win32::Graphics::Gdi::UpdateWindow(hwnd);
            }
        }
    }

    pub fn text(&self, var: &str) -> String {
        match self.hwnd_by_var(var) {
            Some(hwnd) => unsafe { window_text(hwnd) },
            None => String::new(),
        }
    }

    pub fn is_visible_var(&self, var: &str) -> bool {
        self.hwnd_by_var(var)
            .is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) != 0 })
    }

    pub fn is_enabled_var(&self, var: &str) -> bool {
        self.hwnd_by_var(var)
            .is_some_and(|hwnd| unsafe { IsWindowEnabled(hwnd) != 0 })
    }

    pub fn set_visible(&self, instance: &str, visible: bool) {
        if let Some(hwnd) = self.hwnd_by_instance(instance) {
            unsafe {
                ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    pub fn set_visible_var(&self, var: &str, visible: bool) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    pub fn set_enabled_var(&self, var: &str, enabled: bool) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                EnableWindow(hwnd, i32::from(enabled));
            }
        }
    }

    pub fn set_focus_var(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe { SetFocus(hwnd) };
            // Also when the window is not active yet.
            keep_focus(self.hwnd, hwnd);
        }
    }

    /// `_GUICTRLLISTVIEW_CLICKITEM`: a click selects the row and gives the list
    /// the keyboard.
    pub fn listview_click(&self, var: &str, row: usize) {
        self.set_focus_var(var);
        self.listview_select(var, row);
    }

    /// `GUICtrlSetState($GUI_FOCUS)` of an input: its text gets selected.
    pub fn focus_and_select(&self, var: &str) {
        self.set_focus_var(var);
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe { SendMessageW(hwnd, EM_SETSEL, 0, -1) };
        }
    }

    /// `INPUTPOS1($GUI)` (AutoIt 74800–74803): focus the control with
    /// `instance` (e.g. `"I0171"`, the `$INAME` EDIT of the Product form) and
    /// move its caret to position 0 via [`focus_control_home`]. Returns
    /// `false` for unknown/inactive instances, non-EDIT controls or when focus
    /// cannot be acquired.
    pub fn focus_and_home(&self, instance: &str) -> bool {
        self.hwnd_by_instance(instance)
            .is_some_and(focus_control_home)
    }

    pub fn set_bk_color_var(&self, var: &str, rgb: Option<u32>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let bg = rgb.map_or(PaintBg::Default, PaintBg::Solid);
        let changed = PAINT.with(|paint| {
            let mut paint = paint.borrow_mut();
            let info = paint.get_mut(&(hwnd as isize));
            info.is_some_and(|info| std::mem::replace(&mut info.bg, bg) != bg)
        });
        if changed {
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
        }
    }

    /// `GUICtrlSetColor`: change a control's text foreground colour after
    /// creation (`0x00RRGGBB`, the same RGB convention as
    /// [`Self::set_bk_color_var`]). The stored `COLORREF` is applied by the
    /// form's `WM_CTLCOLORSTATIC` / `WM_CTLCOLOREDIT` / `WM_CTLCOLORLISTBOX` /
    /// `WM_CTLCOLORBTN` handler, and the control is invalidated immediately.
    /// `None` restores the native default (no explicit foreground colour).
    pub fn set_fg_color_var(&self, var: &str, rgb: Option<u32>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let fg = rgb.map(rgb_to_colorref);
        PAINT.with(|paint| {
            if let Some(info) = paint.borrow_mut().get_mut(&(hwnd as isize)) {
                info.fg = fg;
            }
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 1);
        }
    }

    /// Effective text foreground colour (`0x00RRGGBB`) of a control after
    /// [`Self::set_fg_color_var`] / creation-time `ControlSpec::fg`, or
    /// `None` when the native default applies.
    pub fn fg_color_var(&self, var: &str) -> Option<u32> {
        let hwnd = self.hwnd_by_var(var)?;
        PAINT.with(|paint| {
            paint
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|info| info.fg)
                .map(colorref_to_rgb)
        })
    }

    /// `GUICtrlSetState($ctrl, $GUI_UNCHECKED / $GUI_CHECKED /
    /// $GUI_INDETERMINATE)` for checkboxes, radio buttons and tri-state
    /// (`BS_AUTO3STATE`/`BS_3STATE`) boxes via `BM_SETCHECK`: `0` =
    /// unchecked (`BST_UNCHECKED`), `1` = checked (`BST_CHECKED`), `2` =
    /// indeterminate (`BST_INDETERMINATE`).
    pub fn set_check_state(&self, var: &str, state: u8) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, 0x00F1 /* BM_SETCHECK */, usize::from(state), 0);
            }
        }
    }

    /// `BM_GETCHECK` state of a check/radio/tri-state button: `0` unchecked,
    /// `1` checked, `2` indeterminate (a `BS_AUTO3STATE` box cycles
    /// `0 → 1 → 2 → 0` on real clicks).
    pub fn check_state(&self, var: &str) -> u8 {
        match self.hwnd_by_var(var) {
            Some(hwnd) => unsafe {
                SendMessageW(hwnd, 0x00F0 /* BM_GETCHECK */, 0, 0) as u8
            },
            None => 0,
        }
    }

    /// `GUICtrlSetState($ctrl, $GUI_CHECKED / $GUI_UNCHECKED)` for checkboxes
    /// and radio buttons (state `1` / `0`; see [`Self::set_check_state`] for
    /// the tri-state value `2`).
    pub fn set_checked(&self, var: &str, checked: bool) {
        self.set_check_state(var, u8::from(checked));
    }

    /// `true` for checked (`1`) and indeterminate (`2`) buttons, matching the
    /// previous `BM_GETCHECK != 0` behaviour.
    pub fn is_checked(&self, var: &str) -> bool {
        self.check_state(var) != 0
    }

    /// Active control of `var` plus its spec (skips inactive conditional
    /// duplicates, like [`Self::hwnd_by_var`]).
    /// Pixel size of a control (`ControlGetPos`).
    pub fn control_size(&self, var: &str) -> Option<(u32, u32)> {
        let (_, hwnd) = self.active_control(var)?;
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(hwnd, &mut rect) };
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        (size.0 > 0 && size.1 > 0).then_some((size.0 as u32, size.1 as u32))
    }

    pub(super) fn active_control(&self, var: &str) -> Option<(&ControlSpec, HWND)> {
        for (index, spec) in self.specs.iter().enumerate() {
            if spec.var == var
                && let Some(Some(hwnd)) = self.controls.get(index)
            {
                return Some((spec, *hwnd));
            }
        }
        // Buttons made in a loop have no variable of their own.
        self.specs
            .iter()
            .position(|spec| spec.instance == var)
            .and_then(|index| Some((&self.specs[index], (*self.controls.get(index)?)?)))
    }

    /// Cost and maintenance amounts of the building editors: the font follows
    /// the length of the number (45268-45282).
    pub fn fit_amount_fonts(&self) {
        let inputs = (1..=6)
            .map(|index| format!("$IAMOUNT{index}"))
            .chain((1..=2).map(|index| format!("$IMAINTENANCEAMOUNT{index}")));
        for var in inputs {
            if let Some(hwnd) = self.hwnd_by_var(&var) {
                AMOUNT_INPUTS.with(|inputs| inputs.borrow_mut().insert(hwnd as isize));
            }
        }
    }

    // ---- updown ---------------------------------------------------------

    pub fn updown(&self) -> Option<HWND> {
        self.specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.kind == Kind::Updown)
            .and_then(|(index, _)| self.controls.get(index).copied().flatten())
    }
}
