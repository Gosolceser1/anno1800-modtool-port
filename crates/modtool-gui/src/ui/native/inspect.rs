//! Reads windows and controls back, for the tests.

use super::*;
use windows_sys::Win32::Foundation::RECT as WRECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GWL_STYLE, GetClassNameW, GetDlgCtrlID, GetWindowLongPtrW,
    GetWindowRect as GetRect,
};

/// `(hwnd, class, control_id, style, rect)` for every child of `parent`.
pub fn children(parent: HWND) -> Vec<ChildInfo> {
    let mut infos = Vec::new();
    unsafe extern "system" fn callback(child: HWND, lparam: LPARAM) -> i32 {
        let list = unsafe { &mut *(lparam as *mut Vec<ChildInfo>) };
        let mut class = [0u16; 128];
        let len = unsafe { GetClassNameW(child, class.as_mut_ptr(), class.len() as i32) };
        let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
        let mut rect: WRECT = unsafe { std::mem::zeroed() };
        unsafe { GetRect(child, &mut rect) };
        list.push(ChildInfo {
            hwnd: child as isize,
            class,
            id: unsafe { GetDlgCtrlID(child) },
            style: unsafe { GetWindowLongPtrW(child, GWL_STYLE) as u32 },
            rect: (
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            ),
        });
        1
    }
    unsafe {
        EnumChildWindows(
            parent,
            Some(callback),
            &mut infos as *mut Vec<ChildInfo> as LPARAM,
        );
    }
    infos
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildInfo {
    pub hwnd: isize,
    pub class: String,
    pub id: i32,
    pub style: u32,
    pub rect: (i32, i32, i32, i32),
}

/// Number of ListView controls that currently hold per-row colour state
/// on this thread (tests/evidence helper for cleanup on clear/destroy).
pub fn colored_listview_count() -> usize {
    LISTVIEW_COLORS.with(|colors| colors.borrow().len())
}

/// Number of ListView controls that currently hold a small icon image
/// list on this thread (tests/evidence helper for cleanup on destroy).
pub fn icon_listview_count() -> usize {
    LISTVIEW_ICONS.with(|icons| icons.borrow().len())
}

/// Number of controls with stored `WM_CTLCOLOR*` paint state on this
/// thread (tests/evidence helper for form-destroy cleanup).
pub fn paint_info_count() -> usize {
    PAINT.with(|paint| paint.borrow().len())
}

/// Number of live drag-handle subclasses (`$GUI_WS_EX_PARENTDRAG` pictures)
/// tracked in `DRAG_PROCS` on this thread.
pub fn drag_subclass_count() -> usize {
    DRAG_PROCS.with(|procs| procs.borrow().len())
}

/// Current depth of the thread-local modal window stack ([`ModalScope`]).
pub fn modal_scope_depth() -> usize {
    MODAL_STACK.with(|stack| stack.borrow().len())
}

/// Width and height of a bitmap.
pub fn bitmap_dimensions(handle: isize) -> Option<(i32, i32)> {
    pictures::size(handle as HBITMAP)
}

/// One pixel of a bitmap: red, green, blue, alpha.
pub fn bitmap_pixel(handle: isize, x: u32, y: u32) -> Option<[u8; 4]> {
    let image = pictures::pixels(handle as HBITMAP)?;
    image.get_pixel_checked(x, y).map(|pixel| pixel.0)
}

/// What a control draws, on black.
pub fn drawn(control: HWND) -> Option<image::RgbaImage> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PRF_CLIENT, WM_PRINTCLIENT};
    let mut rect: WRECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(control, &mut rect) };
    let empty = image::RgbaImage::new(rect.right as u32, rect.bottom as u32);
    let picture = Picture::new(&empty)?;
    unsafe {
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let old = SelectObject(hdc, picture.handle() as HGDIOBJ);
        SendMessageW(control, WM_PRINTCLIENT, hdc as usize, PRF_CLIENT as isize);
        SelectObject(hdc, old);
        DeleteDC(hdc);
    }
    pictures::pixels(picture.handle())
}

/// Name and height of the font a control was given. Windows draws with a
/// substitute if there is no font of that name.
pub fn font_face(hwnd: HWND) -> Option<(String, i32)> {
    use windows_sys::Win32::Graphics::Gdi::LOGFONTW;
    unsafe {
        let font = SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0) as HGDIOBJ;
        let mut logfont: LOGFONTW = std::mem::zeroed();
        let size = size_of::<LOGFONTW>() as i32;
        if GetObjectW(font, size, (&raw mut logfont).cast()) == 0 {
            return None;
        }
        let name = String::from_utf16_lossy(&logfont.lfFaceName);
        Some((name.trim_end_matches('\0').to_owned(), logfont.lfHeight))
    }
}
