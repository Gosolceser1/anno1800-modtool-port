//! Files, folders and web pages in the program the user has for them.

use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::w;

use crate::ui::native::wide;

/// Like a double-click on `target`. Test programs open nothing.
pub fn open(target: &str) {
    if crate::program::paths::is_test_program() {
        return;
    }
    let (none, target) = (std::ptr::null(), wide(target));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            target.as_ptr(),
            none,
            none,
            SW_SHOWNORMAL,
        )
    };
}
