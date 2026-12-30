//! Messages, questions and the status line.

use super::*;

/// Timer id of [`status`] on `$LBAPPTITLE`.
pub(super) const STATUS_TIMER: usize = 0x5354;

/// `STATUS` (53406): short text in the middle of the editor's title bar.
/// `clear_ms` > 0 empties it again after that time; 0 keeps it.
pub fn status(text: &str, clear_ms: u32) {
    unsafe extern "system" fn clear(label: HWND, _: u32, id: usize, _: u32) {
        unsafe {
            KillTimer(label, id);
            SetWindowTextW(label, [0u16].as_ptr());
        }
    }
    let label = STATUS_LABEL.with(Cell::get) as HWND;
    let text = wide(text);
    unsafe {
        if label.is_null() || IsWindow(label) == 0 {
            return;
        }
        SetWindowTextW(label, text.as_ptr());
        // The caller goes on working on this thread, so paint now.
        UpdateWindow(label);
        if clear_ms > 0 {
            SetTimer(label, STATUS_TIMER, clear_ms, Some(clear));
        } else {
            KillTimer(label, STATUS_TIMER);
        }
    }
}

/// Close every message by itself after this many milliseconds, so tests that
/// run on screen do not wait for a click (`MODTOOL_TEST_POPUP_MS`).
pub(crate) fn test_popup_ms() -> Option<u32> {
    std::env::var("MODTOOL_TEST_POPUP_MS").ok()?.parse().ok()
}

/// Show a message in the original's own style: `YESNO` (55523) for `MB_YESNO`
/// / `MB_YESNOCANCEL`, otherwise `SHOWINFOMSG` (55416) with its OK button.
/// `title` is only shown when it says more than the program name.
pub fn message_box(owner: HWND, text: &str, title: &str, flags: u32) -> i32 {
    let Some((resources, lang)) = MESSAGE_CONTEXT.with(|context| context.borrow().clone()) else {
        let text = wide(text);
        let title = wide(title);
        return unsafe { MessageBoxW(owner, text.as_ptr(), title.as_ptr(), flags) };
    };
    let header = if title.starts_with("ModTool") || title.starts_with("Anno 1800 ModTool") {
        ""
    } else {
        title
    };
    let close = test_popup_ms();
    if matches!(flags & 0xF, 3 | 4) {
        let options = crate::windows::popups::YesNoOptions {
            header,
            text,
            cancel: flags & 0xF == 3,
            close_ms: close.unwrap_or(0),
        };
        return match crate::windows::popups::yes_no(owner, lang, &resources, &options) {
            crate::windows::popups::YesNoResult::Yes => 6,
            crate::windows::popups::YesNoResult::No => 7,
            crate::windows::popups::YesNoResult::Cancel => 2,
        };
    }
    let options = crate::windows::popups::InfoMsgOptions {
        header: header.to_owned(),
        text: text.to_owned(),
        close_ms: close.unwrap_or(0),
        parent: Some(owner),
        ..Default::default()
    };
    crate::windows::popups::run_info_msg(owner, &options, &resources);
    1
}
