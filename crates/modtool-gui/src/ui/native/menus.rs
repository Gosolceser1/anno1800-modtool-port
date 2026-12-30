//! Menus of a window.

use super::*;

impl NativeForm {
    pub(super) fn install_menus(&mut self, menus: &'static [MenuSpec], lang: Lang) {
        let mut next_id = MENU_ID_BASE;
        for menu in menus {
            let handle = unsafe { CreatePopupMenu() };
            if handle.is_null() {
                continue;
            }
            for item in menu.items {
                let text = match lang {
                    Lang::German => item.text_de,
                    _ => item.text_en,
                };
                if item.separator || text.is_empty() {
                    unsafe {
                        let _ = AppendMenuW(handle, MF_SEPARATOR, 0, std::ptr::null());
                    }
                } else {
                    let text_wide = wide(text);
                    let id = next_id;
                    next_id += 1;
                    if !item.var.is_empty() {
                        self.menu_items.insert(item.var, id);
                    }
                    unsafe {
                        let flags = MF_STRING | if item.disabled { MF_GRAYED } else { 0 };
                        let _ = AppendMenuW(handle, flags, id as usize, text_wide.as_ptr());
                    }
                }
            }
            self.menu_handles.push(handle as usize);
        }
    }

    /// The menu item variable for a `WM_COMMAND` id (20000+).
    pub fn menu_var_by_id(&self, id: u32) -> Option<&'static str> {
        self.menu_items
            .iter()
            .find(|(_, command)| **command == id)
            .map(|(var, _)| *var)
    }

    /// Take the HMENU whose owner variable is `owner_var`.
    pub fn menu_for_owner(&self, owner_var: &str) -> Option<HMENU> {
        for (menu_index, menu) in self.menus.iter().enumerate() {
            if menu.owner == owner_var {
                return self
                    .menu_handles
                    .get(menu_index)
                    .copied()
                    .map(|h| h as HMENU);
            }
        }
        None
    }

    /// Take the HMENU created for menu variable `menu_var` (e.g.
    /// `$MBUILDMENUCONTEXT`, which `SHOWMENU` displays for build-menu buttons).
    pub fn menu_for_var(&self, menu_var: &str) -> Option<HMENU> {
        for (menu_index, menu) in self.menus.iter().enumerate() {
            if menu.var == menu_var {
                return self
                    .menu_handles
                    .get(menu_index)
                    .copied()
                    .map(|h| h as HMENU);
            }
        }
        None
    }

    /// `GUICtrlSetData` / `GUICtrlSetState` for a menu item.
    pub fn set_menu_item(&self, menu_var: &str, item_var: &str, text: &str, enabled: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MFS_ENABLED, MFS_GRAYED, MIIM_STATE, MIIM_STRING,
        };
        let (Some(menu), Some(&id)) = (self.menu_for_var(menu_var), self.menu_items.get(item_var))
        else {
            return;
        };
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as u32;
        // Not ModifyMenuW: that takes the picture away.
        info.fMask = MIIM_STRING | MIIM_STATE;
        info.fState = if enabled { MFS_ENABLED } else { MFS_GRAYED };
        let mut text = wide(text);
        info.dwTypeData = text.as_mut_ptr();
        unsafe {
            SetMenuItemInfoW(menu, id, 0 /* by command */, &info)
        };
    }

    /// `SHOWMENU` (59927): a named popup menu below a control, or else at the
    /// cursor. Returns the chosen command id.
    pub fn show_menu_var(&self, menu_var: &str, below: Option<&str>) -> Option<u32> {
        let menu = self.menu_for_var(menu_var)?;
        let anchor = below.and_then(|var| self.hwnd_by_var(var));
        self.show_menu_handle(menu, anchor, anchor.is_none())
    }

    /// `_GUICTRLMENU_SETITEMBMP`: the picture in front of a menu item, in
    /// 32x32. `None` takes it away.
    pub fn set_menu_picture(&self, item: &str, file: Option<&Path>) {
        let Some(&id) = self.menu_items.get(item) else {
            return;
        };
        let picture = file.and_then(|file| Picture::from_file(file, 32, 32));
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_BITMAP;
        info.hbmpItem = picture
            .as_ref()
            .map_or(std::ptr::null_mut(), Picture::handle);
        for &menu in &self.menu_handles {
            unsafe {
                SetMenuItemInfoW(menu as HMENU, id, 0 /* by command */, &info)
            };
        }
        let mut pictures = self.menu_pictures.borrow_mut();
        match picture {
            Some(picture) => pictures.insert(id, picture),
            None => pictures.remove(&id),
        };
    }

    /// Picture in front of a menu item, for tests.
    pub fn menu_item_bitmap(&self, menu_var: &str, item_id: u32) -> Option<isize> {
        let menu = self.menu_for_var(menu_var)?;
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_BITMAP;
        let ok = unsafe {
            GetMenuItemInfoW(menu, item_id, 0 /* MF_BYCOMMAND */, &mut info)
        };
        if ok == 0 || info.hbmpItem.is_null() {
            None
        } else {
            Some(info.hbmpItem as isize)
        }
    }

    pub(super) fn show_menu_handle(
        &self,
        menu: HMENU,
        anchor: Option<HWND>,
        at_cursor: bool,
    ) -> Option<u32> {
        let (mut x, mut y) = (0i32, 0i32);
        unsafe {
            if at_cursor {
                let mut point: POINT = std::mem::zeroed();
                GetCursorPos(&mut point);
                x = point.x;
                y = point.y;
            } else if let Some(owner) = anchor {
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(owner, &mut rect);
                x = rect.left;
                y = rect.bottom;
            }
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            if command == 0 {
                None
            } else {
                Some(command as u32)
            }
        }
    }

    /// Show a menu at the cursor or at the bottom of its owner control.
    pub fn show_menu_at(&self, owner_var: &str, at_cursor: bool) -> Option<u32> {
        let menu = self.menu_for_owner(owner_var)?;
        self.show_menu_handle(menu, self.hwnd_by_var(owner_var), at_cursor)
    }
}
