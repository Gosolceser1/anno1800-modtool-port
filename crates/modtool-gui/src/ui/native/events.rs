//! Events of the windows and who gets them.

use super::*;

/// Notifications from the native window procedure, drained by the main loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiEvent {
    /// `WM_COMMAND` from a child control: `id` = control id, `code` = notification.
    Command { window: isize, id: u32, code: u16 },
    /// `WM_COMMAND` from an HMENU item (`lParam == 0`).
    MenuCommand { window: isize, id: u32 },
    /// `WM_NOTIFY` (ListView item change etc.).
    Notify { window: isize, id: u32, code: u32 },
    /// Right-click; `target` is the control under the mouse.
    ContextMenu { window: isize, target: isize },
    /// The left button went up over the window or a disabled control.
    MouseUp { window: isize },
    /// `WM_CLOSE`.
    Close { window: isize },
    /// `WM_DESTROY`.
    Destroyed { window: isize },
    /// A key-down intercepted by the message pump (F1-F10, Enter, Escape, ...).
    Key { vk: u32, ctrl: bool, window: isize },
    /// Alt + left click on a control (71605); the control does not get it.
    AltClick { window: isize, target: isize },
    /// `WM_MOUSEWHEEL` not used by a control: `steps` > 0 is up, `x`/`y` are
    /// client coordinates of the form.
    Wheel {
        window: isize,
        steps: i32,
        x: i32,
        y: i32,
    },
}

impl UiEvent {
    /// Top-level window the event belongs to.
    pub fn window(&self) -> isize {
        match self {
            Self::Command { window, .. }
            | Self::MenuCommand { window, .. }
            | Self::Notify { window, .. }
            | Self::ContextMenu { window, .. }
            | Self::AltClick { window, .. }
            | Self::MouseUp { window }
            | Self::Close { window }
            | Self::Destroyed { window }
            | Self::Wheel { window, .. }
            | Self::Key { window, .. } => *window,
        }
    }
}

pub(super) fn push_event(event: UiEvent) {
    EVENTS.with(|queue| queue.borrow_mut().push(event));
}

/// Drain all native notifications received since the last call.
pub fn drain_events() -> Vec<UiEvent> {
    let mut events = EVENTS.take();
    events.retain(|event| {
        let handler = handler_of(event.window() as HWND);
        if let Some(handler) = handler {
            handler(*event);
        }
        handler.is_none()
    });
    events
}

/// From now on `handler` gets the events of `window` and nobody else, whichever
/// dialog is open.
pub fn handle_events(window: HWND, handler: fn(UiEvent)) {
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(window as isize, handler));
}

pub(super) fn handler_of(window: HWND) -> Option<fn(UiEvent)> {
    let window = unsafe { GetAncestor(window, GA_ROOT) } as isize;
    HANDLERS.with_borrow(|handlers| handlers.get(&window).copied())
}
