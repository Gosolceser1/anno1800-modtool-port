//! The system's dialogs to choose a file (`FileOpenDialog`) or a folder
//! (`FileSelectFolder`).

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::core::GUID;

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

/// The class and the interfaces of the folder dialog (shobjidl.h).
const CLSID_FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xdc1c5a9c_e88a_4dde_a5a1_60f82a20aef7);
const IID_FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
const IID_SHELL_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHCreateItemFromParsingName(
        path: *const u16,
        context: *mut c_void,
        interface: *const GUID,
        item: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, model: u32) -> i32;
    fn CoCreateInstance(
        class: *const GUID,
        outer: *mut c_void,
        context: u32,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> i32;
    fn CoTaskMemFree(pointer: *const c_void);
}

/// A COM object that is released at the end.
struct Com(*mut c_void);

impl Com {
    /// Call the method with this number in the interface.
    unsafe fn call(&self, method: usize, first: usize, second: usize) -> i32 {
        type Method = unsafe extern "system" fn(*mut c_void, usize, usize) -> i32;
        unsafe {
            let table = *self.0.cast::<*const Method>();
            (*table.add(method))(self.0, first, second)
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        const RELEASE: usize = 2;
        unsafe { self.call(RELEASE, 0, 0) };
    }
}

/// The dialog starts in `folder`; without one where it was closed last.
pub(crate) fn pick_folder(owner: HWND, title: &str, folder: &Path) -> Option<PathBuf> {
    // Numbers of the methods of `IFileOpenDialog` and `IShellItem`.
    const SHOW: usize = 3;
    const SET_OPTIONS: usize = 9;
    const SET_FOLDER: usize = 12;
    const SET_TITLE: usize = 17;
    const GET_RESULT: usize = 20;
    const GET_DISPLAY_NAME: usize = 5;
    // FOS_PICKFOLDERS and FOS_FORCEFILESYSTEM
    const FOLDERS_ONLY: usize = 0x60;
    const FILE_SYSTEM_PATH: usize = 0x8005_8000;

    let created = |code: i32, object: *mut c_void| (code >= 0).then_some(Com(object));
    let mut object = std::ptr::null_mut();
    unsafe {
        CoInitializeEx(std::ptr::null(), 2);
        let code = CoCreateInstance(
            &CLSID_FILE_OPEN_DIALOG,
            std::ptr::null_mut(),
            1,
            &IID_FILE_OPEN_DIALOG,
            &mut object,
        );
        let dialog = created(code, object)?;
        dialog.call(SET_OPTIONS, FOLDERS_ONLY, 0);
        dialog.call(SET_TITLE, wide(title).as_ptr() as usize, 0);
        if folder.is_dir() {
            let path = wide(&folder.to_string_lossy());
            let code = SHCreateItemFromParsingName(
                path.as_ptr(),
                std::ptr::null_mut(),
                &IID_SHELL_ITEM,
                &mut object,
            );
            if let Some(item) = created(code, object) {
                dialog.call(SET_FOLDER, item.0 as usize, 0);
            }
        }
        if dialog.call(SHOW, owner as usize, 0) < 0 {
            return None;
        }
        let code = dialog.call(GET_RESULT, (&raw mut object) as usize, 0);
        let item = created(code, object)?;
        let mut name: *mut u16 = std::ptr::null_mut();
        if item.call(GET_DISPLAY_NAME, FILE_SYSTEM_PATH, (&raw mut name) as usize) < 0 {
            return None;
        }
        let length = (0..).take_while(|&at| *name.add(at) != 0).count();
        let path = path_of(std::slice::from_raw_parts(name, length));
        CoTaskMemFree(name.cast());
        path
    }
}
