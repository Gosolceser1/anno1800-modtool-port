//! Tips shown over controls.

use super::*;

/// Controls that currently have a native tool registered on their form's
/// tooltip window: control hwnd -> (owner form hwnd, tooltip hwnd). Entries
/// are added by the spec tooltip pass and by [`NativeForm::ensure_tip`] /
/// [`NativeForm::update_tip`], and removed when the form is destroyed.
pub(super) struct TipTool {
    pub(super) form: isize,
    pub(super) tooltip: isize,
}

/// `cbSize` accepted by the `tooltips_class32` control: the size of
/// `TTTOOLINFOW` up to (and excluding) the trailing `lpReserved` field that
/// the Windows SDK added for WinXP+. Passing `size_of::<TTTOOLINFOW>()`
/// (72 bytes on x64) makes `TTM_ADDTOOLW` / `TTM_GETTOOLINFOW` return FALSE.
pub(super) fn toolinfo_size() -> u32 {
    std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32
}

/// Drop the tooltip registration bookkeeping of one control.
pub(super) fn clear_tip_tool(hwnd: HWND) {
    TIP_TOOLS.with(|tools| {
        tools.borrow_mut().remove(&(hwnd as isize));
    });
}

impl NativeForm {
    pub(super) fn install_tooltips(&mut self, resources: &Resources, lang: Lang) {
        let _ = resources;
        let class = wide("tooltips_class32");
        let tooltip = unsafe {
            CreateWindowExW(
                0x0000_0008, // WS_EX_TOPMOST
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                0,
                0,
                0,
                0,
                self.hwnd,
                std::ptr::null_mut(),
                self.hinstance,
                std::ptr::null(),
            )
        };
        if tooltip.is_null() {
            return;
        }
        self.tooltip = tooltip;
        let tip_width = 420isize;
        unsafe {
            SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, 0, tip_width);
        }
        for (index, spec) in self.specs.iter().enumerate() {
            let Some(control) = self.controls[index] else {
                continue;
            };
            let tip = spec.tooltip(lang);
            if tip.is_empty() {
                continue;
            }
            self.add_tip_tool(control, tip);
        }
    }

    /// Add a `TTF_IDISHWND | TTF_SUBCLASS` tool for `control` to this form's
    /// tooltip window and remember it in `TIP_TOOLS`.
    pub(super) fn add_tip_tool(&self, control: HWND, text: &str) -> bool {
        if self.tooltip.is_null() {
            return false;
        }
        let mut buffer = wide(text);
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = toolinfo_size();
        info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        info.hwnd = self.hwnd;
        info.uId = control as usize;
        info.lpszText = buffer.as_mut_ptr();
        let added = unsafe {
            SendMessageW(
                self.tooltip,
                TTM_ADDTOOLW,
                0,
                &info as *const TTTOOLINFOW as isize,
            )
        };
        if added == 0 {
            return false;
        }
        TIP_TOOLS.with(|tools| {
            tools.borrow_mut().insert(
                control as isize,
                TipTool {
                    form: self.hwnd as isize,
                    tooltip: self.tooltip as isize,
                },
            );
        });
        true
    }

    /// Replace the text of an already registered tool via
    /// `TTM_UPDATETIPTEXTW` (the tooltip control copies the string).
    /// `TTM_UPDATETIPTEXTW` returns 0 even when the text was updated, so
    /// there is no meaningful result to check.
    pub(super) fn update_tip_text(&self, control: HWND, text: &str) {
        if self.tooltip.is_null() {
            return;
        }
        let mut buffer = wide(text);
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = toolinfo_size();
        info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        info.hwnd = self.hwnd;
        info.uId = control as usize;
        info.lpszText = buffer.as_mut_ptr();
        unsafe {
            SendMessageW(
                self.tooltip,
                TTM_UPDATETIPTEXTW,
                0,
                &info as *const TTTOOLINFOW as isize,
            );
        }
    }

    /// Whether `control` has a tool registered on this form's tooltip window.
    pub(super) fn tip_registered(&self, control: HWND) -> bool {
        TIP_TOOLS.with(|tools| {
            tools.borrow().get(&(control as isize)).is_some_and(|tool| {
                tool.form == self.hwnd as isize && tool.tooltip == self.tooltip as isize
            })
        })
    }

    /// Register a native tooltip for a control at runtime. Forms always own a
    /// `tooltips_class32` window, so controls created without a
    /// `ControlSpec::tooltip_*` text can gain a `TTF_IDISHWND |
    /// TTF_SUBCLASS` tool after creation; an already registered control just
    /// gets its text updated. Returns `true` when the control has a tool
    /// registered on this form's tooltip window.
    pub fn ensure_tip(&self, var: &str, text: &str) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        if self.tooltip.is_null() {
            return false;
        }
        if self.tip_registered(hwnd) {
            self.update_tip_text(hwnd, text);
            true
        } else {
            self.add_tip_tool(hwnd, text)
        }
    }

    /// Whether a control has a registered native tooltip (from its
    /// `ControlSpec::tooltip_*` at creation or added with
    /// [`Self::ensure_tip`] / [`Self::update_tip`]).
    pub fn has_tip(&self, var: &str) -> bool {
        self.hwnd_by_var(var)
            .is_some_and(|hwnd| self.tip_registered(hwnd))
    }

    /// Text currently registered for a control's native tooltip (`None` when
    /// the control has no tool registered).
    pub fn tip_text(&self, var: &str) -> Option<String> {
        let hwnd = self.hwnd_by_var(var)?;
        if !self.tip_registered(hwnd) {
            return None;
        }
        let mut buffer = vec![0u16; 4096];
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = toolinfo_size();
        info.hwnd = self.hwnd;
        info.uId = hwnd as usize;
        info.lpszText = buffer.as_mut_ptr();
        let found = unsafe {
            SendMessageW(
                self.tooltip,
                TTM_GETTOOLINFOW,
                0,
                &info as *const TTTOOLINFOW as isize,
            )
        };
        if found == 0 {
            return None;
        }
        let len = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..len]))
    }

    /// The `tooltips_class32` window owned by this form (`null` if creation
    /// failed), for diagnostics such as `TTM_GETTOOLCOUNT` /
    /// `TTM_GETMAXTIPWIDTH`.
    pub fn tooltip_hwnd(&self) -> HWND {
        self.tooltip
    }

    /// Update a tooltip after a language switch or a dynamic text change.
    /// Works for controls that had a `ControlSpec` tooltip at creation and
    /// for tips added at runtime; a control without a tool gets one
    /// registered on demand (see [`Self::ensure_tip`]).
    pub fn update_tip(&self, var: &str, text: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        if self.tooltip.is_null() {
            return;
        }
        if self.tip_registered(hwnd) {
            self.update_tip_text(hwnd, text);
        } else {
            self.add_tip_tool(hwnd, text);
        }
    }
}
