//! The Windows browser control in a window (`_IECREATEEMBEDDED` 33462,
//! `GUICtrlCreateObj`).

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, SysAllocString, SysFreeString, SysStringLen};
use windows_sys::Win32::System::Ole::OleInitialize;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, WS_CHILD, WS_EX_CLIENTEDGE, WS_VISIBLE,
};
use windows_sys::core::{BSTR, GUID, HRESULT};
use windows_sys::w;

use crate::ui::form::Rect;
use crate::ui::native::wide;

// Part of every Windows, but not of windows-sys.
#[link(name = "atl", kind = "raw-dylib")]
unsafe extern "system" {
    fn AtlAxWinInit() -> i32;
    fn AtlAxGetControl(window: HWND, control: *mut *mut c_void) -> HRESULT;
}

type Method = unsafe extern "system" fn(*mut c_void) -> HRESULT;
type QueryInterface =
    unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type Location = unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT;
type Navigate = unsafe extern "system" fn(
    *mut c_void,
    BSTR,
    *const c_void,
    *const c_void,
    *const c_void,
    *const c_void,
) -> HRESULT;

const WEB_BROWSER: GUID = GUID::from_u128(0xd30c1661_cdaf_11d0_8a3e_00c04fc9e26e);
// Places in the method table of this interface.
const QUERY_INTERFACE: usize = 0;
const RELEASE: usize = 2;
const GO_BACK: usize = 7;
const GO_FORWARD: usize = 8;
const NAVIGATE: usize = 11;
const LOCATION: usize = 30;

/// The control itself goes away together with its window.
#[derive(Debug)]
pub struct Browser(*mut c_void, HWND);

impl Browser {
    pub fn open(parent: HWND, area: Rect) -> Option<Self> {
        let mut control = null_mut();
        let mut browser = null_mut();
        unsafe {
            OleInitialize(null());
            AtlAxWinInit();
            // The original's browser has a sunken edge.
            let host = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("AtlAxWin"),
                w!("Shell.Explorer.2"),
                WS_CHILD | WS_VISIBLE,
                area.x,
                area.y,
                area.w,
                area.h,
                parent,
                null_mut(),
                null_mut(),
                null(),
            );
            if AtlAxGetControl(host, &mut control) != 0 {
                return None;
            }
            let query: QueryInterface = std::mem::transmute(method(control, QUERY_INTERFACE));
            let found = query(control, &WEB_BROWSER, &mut browser) == 0;
            method(control, RELEASE)(control);
            found.then_some(Self(browser, host))
        }
    }

    /// The window that holds the page.
    pub fn window(&self) -> HWND {
        self.1
    }

    /// Shows `chapter`, a mark in the file `page`.
    pub fn navigate(&self, page: &Path, chapter: &str) {
        let page = page.display().to_string();
        let page = page.replace('%', "%25").replace('#', "%23");
        let address = wide(&format!("file:///{page}#{chapter}"));
        unsafe {
            let navigate: Navigate = std::mem::transmute(method(self.0, NAVIGATE));
            let address = SysAllocString(address.as_ptr());
            navigate(self.0, address, null(), null(), null(), null());
            SysFreeString(address);
        }
    }

    /// What is shown, with the chapter.
    pub fn address(&self) -> String {
        let mut address: BSTR = null();
        unsafe {
            let location: Location = std::mem::transmute(method(self.0, LOCATION));
            location(self.0, &mut address);
            if address.is_null() {
                return String::new();
            }
            let text = std::slice::from_raw_parts(address, SysStringLen(address) as usize);
            let text = String::from_utf16_lossy(text);
            SysFreeString(address);
            text
        }
    }

    pub fn back(&self) {
        unsafe { method(self.0, GO_BACK)(self.0) };
    }

    pub fn forward(&self) {
        unsafe { method(self.0, GO_FORWARD)(self.0) };
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe { method(self.0, RELEASE)(self.0) };
    }
}

unsafe fn method(object: *mut c_void, place: usize) -> Method {
    unsafe {
        let table = *object.cast::<*const Method>();
        *table.add(place)
    }
}
