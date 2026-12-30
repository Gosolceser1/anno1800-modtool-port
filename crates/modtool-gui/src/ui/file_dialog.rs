//! The system's dialogs to choose a file (`FileOpenDialog`) or a folder
//! (`FileSelectFolder`).

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

use crate::ui::native::wide;

/// `filter` holds pairs of name and pattern, each ended by a zero character.
/// `folder` is where the dialog starts, `file` the name it suggests.
pub(crate) fn pick_file(
    owner: HWND,
    title: &str,
    filter: &str,
    folder: &Path,
    file: &str,
) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    for (slot, unit) in path.iter_mut().take(1023).zip(file.encode_utf16()) {
        *slot = unit;
    }
    let filter = wide(filter);
    let title = wide(title);
    let folder = wide(&folder.to_string_lossy());
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrInitialDir = folder.as_ptr();
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags =
        OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
    let chosen = unsafe { GetOpenFileNameW(&mut dialog) } != 0;
    chosen.then(|| path_of(&path)).flatten()
}

fn path_of(text: &[u16]) -> Option<PathBuf> {
    let text = String::from_utf16_lossy(text.split(|&unit| unit == 0).next()?);
    (!text.is_empty()).then(|| PathBuf::from(text))
}

// `BROWSEINFOW` needs a windows-sys feature that this crate does not enable.
#[repr(C)]
struct BrowseInfo {
    owner: HWND,
    root: *mut c_void,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: *const c_void,
    data: isize,
    image: i32,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(info: *const BrowseInfo) -> *mut c_void;
    fn SHGetPathFromIDListW(item: *const c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(pointer: *const c_void);
}

unsafe extern "system" fn select_first_folder(
    dialog: HWND,
    message: u32,
    _: isize,
    folder: isize,
) -> i32 {
    const BFFM_INITIALIZED: u32 = 1;
    const BFFM_SETSELECTIONW: u32 = 0x0400 + 0x67;
    if message == BFFM_INITIALIZED {
        unsafe { SendMessageW(dialog, BFFM_SETSELECTIONW, 1, folder) };
    }
    0
}

/// `folder` is selected when the dialog opens.
pub(crate) fn pick_folder(owner: HWND, title: &str, folder: &Path) -> Option<PathBuf> {
    const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    const BIF_EDITBOX: u32 = 0x0010;
    let title = wide(title);
    let folder = wide(&folder.to_string_lossy());
    let mut display_name = [0u16; 260];
    let info = BrowseInfo {
        owner,
        root: std::ptr::null_mut(),
        display_name: display_name.as_mut_ptr(),
        title: title.as_ptr(),
        flags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX,
        callback: select_first_folder as *const c_void,
        data: folder.as_ptr() as isize,
        image: 0,
    };
    let item = unsafe { SHBrowseForFolderW(&info) };
    if item.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let found = unsafe { SHGetPathFromIDListW(item, path.as_mut_ptr()) } != 0;
    unsafe { CoTaskMemFree(item) };
    found.then(|| path_of(&path)).flatten()
}
