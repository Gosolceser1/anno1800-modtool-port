//! Whether a frame is worth drawing: only for a picture that can be seen, in
//! the program that the user works with.

use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// The rule. `front` is the process whose window is in front, `own` is this
/// one: a dialog of this program in front is this program in front.
pub(super) fn worth_drawing(visible: bool, minimised: bool, front: Option<u32>, own: u32) -> bool {
    visible && !minimised && front == Some(own)
}

/// The rule for a picture of this program, now.
pub(super) fn is_watched(visible: bool, minimised: bool) -> bool {
    // SAFETY: asks for a number and nothing else.
    let own = unsafe { GetCurrentProcessId() };
    worth_drawing(visible, minimised, front_process(own), own)
}

/// The process that the window in front belongs to; None: no window is in
/// front, as while the user goes from one program to another.
fn front_process(own: u32) -> Option<u32> {
    #[cfg(test)]
    match said::now() {
        said::Front::Windows => {}
        said::Front::This => return Some(own),
        said::Front::Another => return Some(own.wrapping_add(1)),
    }
    let _ = own;
    let mut process = 0;
    // SAFETY: a window that has gone meanwhile gives no thread, which is
    // looked at; the number is written before the call returns.
    let thread = unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        GetWindowThreadProcessId(window, &mut process)
    };
    (thread != 0).then_some(process)
}

/// What the tests say is in front, in place of Windows: the desktop that they
/// run on is never the one that the user sees, so no window of theirs is ever
/// in front.
#[cfg(test)]
pub(crate) mod said {
    use std::sync::atomic::{AtomicU8, Ordering};

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(crate) enum Front {
        /// Ask Windows, as the program does.
        Windows,
        /// A window of this program.
        This,
        /// A window of another program.
        Another,
    }

    static FRONT: AtomicU8 = AtomicU8::new(0);

    pub(crate) fn set(front: Front) {
        FRONT.store(front as u8, Ordering::SeqCst);
    }

    pub(super) fn now() -> Front {
        match FRONT.load(Ordering::SeqCst) {
            1 => Front::This,
            2 => Front::Another,
            _ => Front::Windows,
        }
    }

    /// What Windows itself names as the process in front, and this process.
    pub(crate) fn windows_says() -> (Option<u32>, u32) {
        let before = now();
        set(Front::Windows);
        // SAFETY: asks for a number and nothing else.
        let own = unsafe { super::GetCurrentProcessId() };
        let front = super::front_process(own);
        set(before);
        (front, own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_drawn_only_for_a_picture_that_is_seen_in_the_program_in_front() {
        let own = 7;
        assert!(worth_drawing(true, false, Some(own), own));
        assert!(!worth_drawing(false, false, Some(own), own), "hidden");
        assert!(!worth_drawing(true, true, Some(own), own), "minimised");
        assert!(
            !worth_drawing(true, false, Some(8), own),
            "the user works in another program"
        );
        assert!(
            !worth_drawing(true, false, None, own),
            "no window is in front"
        );
        assert!(!worth_drawing(false, true, Some(8), own));
    }
}
