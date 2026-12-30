//! Tab pages.

use super::*;

/// Tab-control bookkeeping: the control index of the `SysTabControl32` and the
/// control indices that belong to each page (in `GUICtrlCreateTabItem` order).
#[derive(Debug, Clone, Default)]
pub(super) struct TabState {
    pub(super) tab_index: usize,
    pub(super) pages: Vec<Vec<usize>>,
}

/// AutoIt tab semantics (GUICtrlCreateTabItem docs): controls created after a
/// non-empty tab item belong to that page until the next tab item; an empty
/// tab item closes the tab structure. Tab items are not windows.
pub(super) fn compute_tab_layout(
    specs: &[ControlSpec],
    lang: Lang,
) -> (Vec<TabState>, Vec<Option<(usize, usize)>>) {
    let mut tabs: Vec<TabState> = Vec::new();
    let mut control_page: Vec<Option<(usize, usize)>> = vec![None; specs.len()];
    let mut current_tab: Option<usize> = None;
    let mut current_page: Option<usize> = None;
    for (index, spec) in specs.iter().enumerate() {
        match spec.kind {
            Kind::Tab => {
                tabs.push(TabState {
                    tab_index: index,
                    pages: Vec::new(),
                });
                current_tab = Some(tabs.len() - 1);
                current_page = None;
            }
            Kind::TabItem => {
                if let Some(tab) = current_tab {
                    if spec.text(lang).is_empty() {
                        control_page[index] = Some((tab, usize::MAX));
                        current_page = None;
                    } else {
                        tabs[tab].pages.push(Vec::new());
                        current_page = Some(tabs[tab].pages.len() - 1);
                        control_page[index] = Some((tab, tabs[tab].pages.len() - 1));
                    }
                }
            }
            _ => {
                if let (Some(tab), Some(page)) = (current_tab, current_page) {
                    tabs[tab].pages[page].push(index);
                    control_page[index] = Some((tab, page));
                }
            }
        }
    }
    (tabs, control_page)
}

impl NativeForm {
    /// Position the `_GUICtrlTab_SetBkColor` background label. The original
    /// computes it as `$ATABPOS + 2 / + $ATAB_RECT[3] + 4 / - 6 / - $ATAB_RECT[3] - 7`
    /// where `$ATAB_RECT = _GUICtrlTab_GetItemRect($tab, -1)` is the tab
    /// control's display rectangle (TCM_GETITEMRECT index -1). The rectangle is
    /// only known at runtime, so it is resolved here after all tab items were
    /// inserted; if Win32 refuses index -1 the standard header height is used.
    pub(super) fn place_tab_background_labels(&self) {
        for (index, spec) in self.specs.iter().enumerate() {
            if spec.condition != crate::ui::form::Condition::TabBkColor {
                continue;
            }
            let Some(label) = self.controls.get(index).copied().flatten() else {
                continue;
            };
            let Some(tab) = self
                .tabs
                .iter()
                .filter(|tab| tab.tab_index < index)
                .max_by_key(|tab| tab.tab_index)
            else {
                continue;
            };
            let Some(tab_hwnd) = self.controls.get(tab.tab_index).copied().flatten() else {
                continue;
            };
            let tab_spec = &self.specs[tab.tab_index];
            let mut display: RECT = unsafe { std::mem::zeroed() };
            let _ = unsafe {
                SendMessageW(
                    tab_hwnd,
                    TCM_GETITEMRECT,
                    usize::MAX, // -1 -> display rectangle
                    &mut display as *mut RECT as isize,
                )
            };
            // TCM_GETITEMRECT(-1) returns FALSE on this Windows version but
            // still fills the display rectangle (bottom = header height, 21);
            // the original `_GUICtrlTab_GetItemRect` also ignores the result
            // and reads the struct, so use the written value whenever valid.
            let top = if display.bottom > 0 && display.bottom < tab_spec.rect.h {
                display.bottom
            } else {
                // Fallback: standard tab row height at the current DPI.
                let dpi = unsafe {
                    let screen = GetDC(std::ptr::null_mut());
                    let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
                    ReleaseDC(std::ptr::null_mut(), screen);
                    if dpi <= 0 { 96 } else { dpi }
                };
                ((21.0 * dpi as f32) / 96.0).round() as i32
            };
            let x = tab_spec.rect.x + 2;
            let y = tab_spec.rect.y + top + 4;
            let w = tab_spec.rect.w - 6;
            let h = (tab_spec.rect.h - top - 7).max(1);
            self.set_rect(label, x, y, w, h);
        }
    }

    /// React to `TCN_SELCHANGE` on a Tab control: show the selected page's
    /// controls and hide the other pages, mirroring AutoIt's tab handling.
    pub fn sync_tab_from_control(&self, id: u32) -> bool {
        let Some(index) = id.checked_sub(CONTROL_ID_BASE).map(|v| v as usize) else {
            return false;
        };
        if self.specs.get(index).map(|spec| spec.kind) != Some(Kind::Tab) {
            return false;
        }
        let Some(tab) = self.tabs.iter().find(|tab| tab.tab_index == index) else {
            return false;
        };
        let Some(tab_hwnd) = self.controls.get(index).copied().flatten() else {
            return false;
        };
        let selected = unsafe { SendMessageW(tab_hwnd, TCM_GETCURSEL, 0, 0) };
        let selected = if selected < 0 { 0 } else { selected as usize };
        self.apply_tab_page(tab, selected);
        true
    }

    pub(super) fn apply_tab_page(&self, tab: &TabState, selected: usize) {
        for (page, controls) in tab.pages.iter().enumerate() {
            let show = page == selected;
            for &control_index in controls {
                if let Some(hwnd) = self.controls.get(control_index).copied().flatten() {
                    unsafe {
                        // What was created hidden stays hidden on its page.
                        let visible = show && self.specs[control_index].visible;
                        ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
                    }
                }
            }
        }
    }

    /// Select a tab page programmatically (used by tests); the original
    /// selects pages with the mouse or `GUICtrlSetState(-1, $GUI_SHOW)`.
    pub fn select_tab(&self, tab_var: &str, page: usize) -> bool {
        let Some((index, _)) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)
        else {
            return false;
        };
        let Some(tab) = self.tabs.iter().find(|tab| tab.tab_index == index) else {
            return false;
        };
        if page >= tab.pages.len() {
            return false;
        }
        let Some(tab_hwnd) = self.controls.get(index).copied().flatten() else {
            return false;
        };
        unsafe {
            SendMessageW(tab_hwnd, 0x130C /* TCM_SETCURSEL */, page, 0);
        }
        self.apply_tab_page(tab, page);
        true
    }

    /// Currently selected page of a named tab control (`TCM_GETCURSEL`).
    pub fn tab_selected(&self, tab_var: &str) -> Option<usize> {
        let (index, _) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)?;
        let tab_hwnd = self.controls.get(index).copied().flatten()?;
        let selected = unsafe { SendMessageW(tab_hwnd, TCM_GETCURSEL, 0, 0) };
        if selected < 0 {
            None
        } else {
            Some(selected as usize)
        }
    }

    /// Number of tab pages (GUICtrlCreateTabItem with non-empty text).
    pub fn tab_page_count(&self, tab_var: &str) -> usize {
        self.specs
            .iter()
            .position(|spec| spec.var == tab_var && spec.kind == Kind::Tab)
            .and_then(|index| self.tabs.iter().find(|tab| tab.tab_index == index))
            .map(|tab| tab.pages.len())
            .unwrap_or(0)
    }

    /// Number of Win32 tab items inserted into a named tab control.
    pub fn tab_item_count(&self, tab_var: &str) -> usize {
        let Some((index, _)) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)
        else {
            return 0;
        };
        let Some(tab_hwnd) = self.controls.get(index).copied().flatten() else {
            return 0;
        };
        let count = unsafe {
            SendMessageW(tab_hwnd, 0x1304 /* TCM_GETITEMCOUNT */, 0, 0)
        };
        count.max(0) as usize
    }

    /// Whether every control of `page` is currently visible.
    pub fn tab_page_visible(&self, tab_var: &str, page: usize) -> bool {
        let Some((index, _)) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)
        else {
            return false;
        };
        let Some(tab) = self.tabs.iter().find(|tab| tab.tab_index == index) else {
            return false;
        };
        let Some(controls) = tab.pages.get(page) else {
            return false;
        };
        let shown = |index: &&usize| self.specs[**index].visible;
        controls.iter().filter(shown).all(|&control_index| {
            self.controls
                .get(control_index)
                .copied()
                .flatten()
                .is_some_and(|hwnd| unsafe {
                    (GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & 0x1000_0000) != 0
                })
        })
    }
}
