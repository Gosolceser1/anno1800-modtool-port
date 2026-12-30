//! Windows that block others, and the message loops.

use super::*;

/// RAII scope registering `hwnd` as the active modal/owned dialog for the
/// current thread. Nested dialogs push on top; while a scope is active the
/// message pumps ignore keyboard/mouse input addressed outside the top
/// window's hierarchy (its disabled owner/parent, sibling forms, ...), so a
/// modal loop never receives parent-input bleed. Dropping the guard pops the
/// scope (also on unwind/early return).
pub struct ModalScope {
    hwnd: isize,
    active: bool,
}

impl ModalScope {
    /// Register a live `hwnd` as the active modal window.
    pub fn enter(hwnd: HWND) -> Self {
        let active = !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0;
        if active {
            MODAL_STACK.with(|stack| stack.borrow_mut().push(hwnd as isize));
        }
        Self {
            hwnd: hwnd as isize,
            active,
        }
    }

    /// The registered window (`null` for a no-op scope around a dead window).
    pub fn hwnd(&self) -> HWND {
        if self.active {
            self.hwnd as HWND
        } else {
            std::ptr::null_mut()
        }
    }
}

impl Drop for ModalScope {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        MODAL_STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            // Scopes unwind LIFO; tolerate out-of-order explicit drops.
            if let Some(position) = stack.iter().rposition(|&entry| entry == self.hwnd) {
                stack.remove(position);
            }
        });
    }
}

/// Topmost live modal window on this thread (`None` when no [`ModalScope`] is
/// active). Dead entries are pruned automatically.
pub fn active_modal_window() -> Option<HWND> {
    MODAL_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        while let Some(&top) = stack.last() {
            if top == 0 || unsafe { IsWindow(top as HWND) } == 0 {
                stack.pop();
                continue;
            }
            return Some(top as HWND);
        }
        None
    })
}

/// True when `target` is `active` itself or one of its child/owned windows
/// (`GetParent` returns the parent for child windows and the owner for popup
/// windows). Bounded walk guards against cycles.
pub fn window_belongs_to(active: HWND, target: HWND) -> bool {
    if active.is_null() || target.is_null() {
        return false;
    }
    if active == target {
        return true;
    }
    let mut current = target;
    for _ in 0..64 {
        let parent = unsafe { GetParent(current) };
        if parent.is_null() || parent == current {
            return false;
        }
        if parent == active {
            return true;
        }
        current = parent;
    }
    false
}

/// True when `hwnd` is alive and enabled together with every actual
/// child-parent in its chain. The walk stops at the top-level window: an
/// owned popup's disabled owner does not disable the popup's own input.
pub fn window_input_enabled(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let mut current = hwnd;
    for _ in 0..64 {
        if unsafe { IsWindow(current) } == 0 || unsafe { IsWindowEnabled(current) } == 0 {
            return false;
        }
        let style = unsafe { GetWindowLongPtrW(current, GWL_STYLE) } as u32;
        if style & 0x4000_0000 /* WS_CHILD */ == 0 {
            return true;
        }
        let parent = unsafe { GetParent(current) };
        if parent.is_null() || parent == current {
            return true;
        }
        current = parent;
    }
    true
}

pub(super) fn is_keyboard_message(message: u32) -> bool {
    // WM_KEYDOWN .. WM_UNICHAR (0x0100..=0x0109).
    (0x0100..=0x0109).contains(&message)
}

pub(super) fn is_mouse_message(message: u32) -> bool {
    // WM_MOUSEMOVE .. WM_MOUSEHWHEEL, non-client mouse, hover.
    (0x0200..=0x020E).contains(&message)
        || (0x00A0..=0x00AD).contains(&message)
        || (0x02A0..=0x02A3).contains(&message)
}

/// Turn Alt + left click on a control into [`UiEvent::AltClick`]. The mouse
/// position decides, so disabled controls work too (`GETCURRENTCONTROL`).
pub(super) fn take_alt_click(message: &MSG) -> bool {
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const VK_MENU: i32 = 0x12;
    if message.message != WM_LBUTTONDOWN || unsafe { GetKeyState(VK_MENU) } >= 0 {
        return false;
    }
    unsafe {
        let window = windows_sys::Win32::UI::WindowsAndMessaging::GetAncestor(message.hwnd, 2);
        let mut point = message.pt;
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(window, &mut point);
        let target = windows_sys::Win32::UI::WindowsAndMessaging::ChildWindowFromPointEx(
            window, point, 0x0001, /* CWP_SKIPINVISIBLE */
        );
        if target.is_null() || target == window {
            return false;
        }
        push_event(UiEvent::AltClick {
            window: window as isize,
            target: target as isize,
        });
    }
    true
}

/// Pure routing decision for the message pump: true when the input message
/// `message` addressed to `target` must be dropped because
/// * `target` (or a child-parent ancestor) is disabled, or
/// * a modal scope `active_modal` is set and the message is keyboard/mouse
///   input addressed outside the active modal window's hierarchy (disabled
///   owner/parent, sibling form, ...).
///
/// Non-input messages (paint, command, notify, close, ...) and thread
/// messages without a window target are never dropped.
pub fn should_drop_pump_message(active_modal: Option<HWND>, target: HWND, message: u32) -> bool {
    if target.is_null() {
        return false;
    }
    if !is_keyboard_message(message) && !is_mouse_message(message) {
        return false;
    }
    if !window_input_enabled(target) {
        return true;
    }
    if let Some(active) = active_modal
        && !window_belongs_to(active, target)
        && handler_of(target).is_none()
    {
        return true;
    }
    false
}

/// RAII `EnableWindow(parent, FALSE/TRUE)` guard for blocking modal loops: only
/// a live parent that was enabled is disabled, and its previous state is
/// restored on drop (including early return/unwind). Input routing for the
/// dialog is handled by [`ModalScope`] / [`pump_modal_messages`].
pub struct ModalParentGuard {
    parent: HWND,
    restore: bool,
}

impl ModalParentGuard {
    /// Disable `parent` while the modal dialog is open.
    pub fn disable(parent: HWND) -> Self {
        let alive = !parent.is_null() && unsafe { IsWindow(parent) } != 0;
        let was_enabled = alive && unsafe { IsWindowEnabled(parent) } != 0;
        if was_enabled {
            unsafe {
                EnableWindow(parent, 0);
            }
        }
        Self {
            parent,
            restore: was_enabled,
        }
    }

    /// The guarded parent handle (may be `null`).
    pub fn parent(&self) -> HWND {
        self.parent
    }

    /// Re-enable the parent now (idempotent; `Drop` becomes a no-op).
    pub fn restore(&mut self) {
        if self.restore && !self.parent.is_null() && unsafe { IsWindow(self.parent) } != 0 {
            unsafe {
                EnableWindow(self.parent, 1);
            }
        }
        self.restore = false;
    }
}

impl Drop for ModalParentGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Pump messages for up to `timeout_ms`; intercepts key-down messages into
/// [`UiEvent::Key`]. Returns `false` once `WM_QUIT` was received.
///
/// Input routing (P2 #15): keyboard/mouse messages are ignored when they are
/// addressed to a disabled window (or child of one, see
/// [`should_drop_pump_message`]) or, while a [`ModalScope`] is active, to any
/// window outside the active modal dialog's hierarchy. Key-downs for the
/// active hierarchy become [`UiEvent::Key`]; typing is forwarded to EDIT and
/// ComboBox controls (other controls keep the swallow-to-shortcut behaviour
/// unless [`pump_modal_messages`] is used, which runs `IsDialogMessageW`).
pub fn pump_messages(timeout_ms: u32) -> bool {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let active = active_modal_window();
    let mut keep_going = true;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while next_message(&mut message) {
            if message.message == WM_QUIT {
                keep_going = false;
                break;
            }
            if should_drop_pump_message(active, message.hwnd, message.message) {
                continue;
            }
            if take_alt_click(&message) {
                continue;
            }
            // F10 arrives as WM_SYSKEYDOWN.
            let f10 = message.message == 0x0104 && message.wParam == 0x79;
            if message.message == WM_KEYDOWN || f10 {
                let vk = message.wParam as u32;
                let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                push_event(UiEvent::Key {
                    vk,
                    ctrl,
                    window: message.hwnd as isize,
                });
                if f10 {
                    continue;
                }
                // Like AutoIt's message loop: Tab and arrow keys move between
                // controls, everything else goes to the focused control.
                let window = windows_sys::Win32::UI::WindowsAndMessaging::GetAncestor(
                    message.hwnd,
                    2, /* GA_ROOT */
                );
                if window.is_null() || IsDialogMessageW(window, &message) == 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    keep_going
}

/// [`pump_messages`] scoped to `active` as the active modal/owned dialog for
/// the duration of the call (registers a [`ModalScope`]).
pub fn pump_messages_for(active: HWND, timeout_ms: u32) -> bool {
    let _scope = ModalScope::enter(active);
    pump_messages(timeout_ms)
}

/// Dialog-aware modal message pump for one owned dialog `active` up to
/// `timeout_ms`:
///
/// * registers `active` as the active modal window ([`ModalScope`]): keyboard
///   and mouse input addressed to its disabled owner/parent or any other
///   window is dropped (no parent-input bleed);
/// * key-downs listed in `intercept` become [`UiEvent::Key`] and are returned
///   without being dispatched (dialog shortcut keys);
/// * every other key-down addressed to `active`/its children is first offered
///   to `IsDialogMessageW(active, …)` (Tab/arrow/default-button/Enter dialog
///   navigation) and otherwise translated/dispatched so the focused
///   EDIT/ComboBox control stays typable;
/// * other input and non-input messages are translated/dispatched normally.
///
/// Returns `(keep_going, events)`: `keep_going` is `false` after `WM_QUIT`;
/// `events` holds the drained native notifications plus intercepted key
/// events. Use [`ModalParentGuard`] alongside to disable/re-enable the owner.
pub fn pump_modal_messages(
    active: HWND,
    intercept: &[u32],
    timeout_ms: u32,
) -> (bool, Vec<UiEvent>) {
    let _scope = ModalScope::enter(active);
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let active_modal = active_modal_window();
    let mut keys = Vec::new();
    let mut keep_going = true;
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while next_message(&mut message) {
            if message.message == WM_QUIT {
                keep_going = false;
                break;
            }
            if should_drop_pump_message(active_modal, message.hwnd, message.message) {
                continue;
            }
            if message.message == WM_KEYDOWN {
                let vk = message.wParam as u32;
                if intercept.contains(&vk) {
                    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                    keys.push(UiEvent::Key {
                        vk,
                        ctrl,
                        window: message.hwnd as isize,
                    });
                    continue;
                }
                if !active.is_null() && IsDialogMessageW(active, &message) != 0 {
                    continue;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let mut events = drain_events();
    events.extend(keys);
    (keep_going, events)
}

/// One step of a small modal loop: the keys in `intercept` become
/// [`UiEvent::Key`], everything else goes to the focused control. Returns
/// whether the program is closing, and the events.
pub(crate) fn pump_shortcuts(intercept: &[u32], timeout_ms: u32) -> (bool, Vec<UiEvent>) {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, timeout_ms, QS_ALLINPUT);
    }
    let mut keys = Vec::new();
    let mut quit = false;
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while next_message(&mut message) {
        if message.message == WM_QUIT {
            quit = true;
            break;
        }
        let vk = message.wParam as u32;
        if message.message == WM_KEYDOWN && intercept.contains(&vk) {
            keys.push(UiEvent::Key {
                vk,
                ctrl: unsafe { GetKeyState(VK_CONTROL as i32) } < 0,
                window: message.hwnd as isize,
            });
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    let mut events = drain_events();
    events.extend(keys);
    (quit, events)
}

/// Take the next waiting message. Test programs skip the real mouse and
/// keyboard, so that work at the computer does not disturb a test on screen.
pub(super) fn next_message(message: &mut MSG) -> bool {
    static TEST: LazyLock<bool> = LazyLock::new(crate::paths::is_test_program);
    while unsafe { PeekMessageW(message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        let input = is_keyboard_message(message.message) || is_mouse_message(message.message);
        if !(input && *TEST && is_real_input()) {
            return true;
        }
    }
    false
}

/// Whether the message just taken comes from a device, not from a program.
pub(super) fn is_real_input() -> bool {
    use windows_sys::Win32::UI::Input::{
        GetCurrentInputMessageSource, IMO_HARDWARE, INPUT_MESSAGE_SOURCE,
    };
    let mut source: INPUT_MESSAGE_SOURCE = unsafe { std::mem::zeroed() };
    unsafe { GetCurrentInputMessageSource(&mut source) != 0 && source.originId == IMO_HARDWARE }
}

/// Block until at least one message arrives (used for tests/smoke where the
/// caller explicitly pumps).
pub fn wait_message() {
    unsafe {
        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 100, QS_ALLINPUT);
    }
}
