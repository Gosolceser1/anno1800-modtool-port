//! What the user is told when the program fails.
//!
//! The program for the user has no console. A failure of its main thread
//! would close every window without a word; the original shows "AutoIt Error"
//! with the line that failed. Here the standard report goes to the file the
//! warnings go to, and a notice names that file.

use std::any::Any;
use std::path::{Path, PathBuf};

use crate::program::app::APP_TITLE;
use crate::ui::native::wide;

/// The notice: what failed, where, and the file with the details.
pub(crate) fn crash_text(message: &str, place: &str, log: &Path) -> String {
    let mut text = String::from("ModTool has to close because of an error:\r\n\r\n");
    text.push_str(message.trim());
    if !place.is_empty() {
        text.push_str("\r\n(");
        text.push_str(place);
        text.push(')');
    }
    text.push_str("\r\n\r\nThe details are in\r\n");
    text.push_str(&log.display().to_string());
    text
}

/// The text a failure carries.
pub(crate) fn message_of(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown error".to_owned()
    }
}

/// Only the thread with the windows ends the program when it fails; a helper
/// thread that fails is written to the file and the program goes on.
pub(crate) fn ends_the_program(thread: Option<&str>) -> bool {
    thread == Some("main")
}

/// From now on a failure of the main thread is shown. The standard report is
/// written first, into `log`, where the warnings of the program go.
pub(crate) fn tell_of_a_crash(log: PathBuf) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // A test program keeps the standard report: the notice would wait for a click.
    if crate::program::paths::is_test_program() {
        return;
    }
    ONCE.call_once(|| set(log));
}

fn set(log: PathBuf) {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |failure| {
        report(failure);
        if !ends_the_program(std::thread::current().name()) {
            return;
        }
        let place = failure
            .location()
            .map(|at| format!("{}:{}", at.file(), at.line()))
            .unwrap_or_default();
        let text = crash_text(&message_of(failure.payload()), &place, &log);
        // On a thread of its own: the windows of the failed thread get no
        // message while the notice is open, so nothing of the program runs
        // again before it ends.
        let _ = std::thread::spawn(move || notice(&text)).join();
    }));
}

fn notice(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
    };
    let (text, title) = (wide(text), wide(APP_TITLE));
    let flags = MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), flags) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_names_the_failure_its_place_and_the_file() {
        let log = Path::new(r"C:\ModTool\warnings.log");
        assert_eq!(
            crash_text(" index out of bounds \n", "src\\a.rs:7", log),
            "ModTool has to close because of an error:\r\n\r\nindex out of bounds\r\n(src\\a.rs:7)\
             \r\n\r\nThe details are in\r\nC:\\ModTool\\warnings.log"
        );
        assert_eq!(
            crash_text("no place", "", log),
            "ModTool has to close because of an error:\r\n\r\nno place\
             \r\n\r\nThe details are in\r\nC:\\ModTool\\warnings.log"
        );
    }

    #[test]
    fn the_text_of_a_failure_is_read_in_both_forms() {
        let fixed: Box<dyn Any + Send> = Box::new("fixed text");
        let built: Box<dyn Any + Send> = Box::new(String::from("built text"));
        let other: Box<dyn Any + Send> = Box::new(7_u32);
        assert_eq!(message_of(fixed.as_ref()), "fixed text");
        assert_eq!(message_of(built.as_ref()), "built text");
        assert_eq!(message_of(other.as_ref()), "unknown error");
    }

    #[test]
    fn only_the_main_thread_ends_the_program() {
        assert!(ends_the_program(Some("main")));
        assert!(!ends_the_program(Some("portraits")));
        assert!(!ends_the_program(None));
    }
}
