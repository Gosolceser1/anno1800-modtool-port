//! The window class, its messages, dragging and windows that move together.

use super::*;

pub(super) const CLASS_NAME: &str = "ModToolNativeGui";

pub(super) static REGISTER_CLASS: Once = Once::new();

pub(super) static INIT_COMMON: Once = Once::new();

pub(super) fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

pub(super) fn ensure_common_controls() {
    INIT_COMMON.call_once(|| unsafe {
        let init = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_WIN95_CLASSES | ICC_USEREX_CLASSES,
        };
        InitCommonControlsEx(&init);
    });
}

pub(super) fn ensure_class_registered() {
    REGISTER_CLASS.call_once(|| unsafe {
        let mut class: WNDCLASSEXW = std::mem::zeroed();
        class.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        class.style = 0;
        class.lpfnWndProc = Some(wnd_proc);
        class.cbClsExtra = 0;
        class.cbWndExtra = 0;
        class.hInstance = hinstance();
        class.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        class.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        class.hbrBackground = std::ptr::null_mut();
        class.lpszMenuName = std::ptr::null();
        let class_name = class_name_wide(CLASS_NAME);
        class.lpszClassName = class_name.as_ptr();
        class.hIconSm = std::ptr::null_mut();
        RegisterClassExW(&class);
    });
}

pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as u32;
                let code = ((wparam >> 16) & 0xFFFF) as u16;
                if lparam == 0 {
                    push_event(UiEvent::MenuCommand {
                        window: hwnd as isize,
                        id,
                    });
                } else {
                    if code == 0x0400 {
                        // EN_UPDATE
                        fit_amount_font(lparam as HWND);
                    }
                    if !is_focus_change(lparam as HWND, code) {
                        push_event(UiEvent::Command {
                            window: hwnd as isize,
                            id,
                            code,
                        });
                    }
                }
                0
            }
            WM_NOTIFY => {
                let header = lparam as *const NMHDR;
                if header.is_null() {
                    return 0;
                }
                let header = &*header;
                if header.code == NM_CUSTOMDRAW {
                    // Custom-draw notifications are answered directly by the
                    // parent window and are never queued as application
                    // events (ListViews without row colours return
                    // CDRF_DODEFAULT, i.e. the previous return value 0).
                    if let Some(result) = handle_button_custom_draw(lparam) {
                        return result;
                    }
                    return handle_listview_custom_draw(lparam);
                }
                if header.code == LVN_COLUMNCLICK {
                    let column = (*(lparam as *const NMLISTVIEW)).iSubItem;
                    list_order::header_clicked(header.hwndFrom, column.max(0) as usize);
                }
                push_event(UiEvent::Notify {
                    window: hwnd as isize,
                    id: header.idFrom as u32,
                    code: header.code,
                });
                0
            }
            WM_CONTEXTMENU => {
                push_event(UiEvent::ContextMenu {
                    window: hwnd as isize,
                    target: wparam as isize,
                });
                0
            }
            WM_CLOSE => {
                push_event(UiEvent::Close {
                    window: hwnd as isize,
                });
                0
            }
            WM_DESTROY => {
                // Drop every per-form bookkeeping entry owned by this window
                // (its child controls are destroyed right after this message;
                // subclassed controls also clean up on WM_NCDESTROY when a
                // control is destroyed individually).
                let form = hwnd as isize;
                BACKGROUNDS.with_borrow_mut(|colors| colors.remove(&form));
                HANDLERS.with_borrow_mut(|handlers| handlers.remove(&form));
                LAST_FOCUS.with_borrow_mut(|focus| focus.remove(&form));
                LISTVIEW_COLORS.with(|colors| {
                    colors.borrow_mut().retain(|_, state| state.form != form);
                });
                clear_listview_icons_for_form(form);
                TIP_TOOLS.with(|tools| {
                    tools.borrow_mut().retain(|_, tool| tool.form != form);
                });
                PAINT.with(|paint| {
                    paint.borrow_mut().retain(|_, info| info.form != form);
                });
                MODAL_STACK.with(|stack| {
                    stack.borrow_mut().retain(|&h| h != form);
                });
                // Do not PostQuitMessage here: QuickLoad/prompt dialogs are
                // destroyed while the main loop is still running. The app
                // loop owns shutdown and closes when the main window is gone.
                push_event(UiEvent::Destroyed {
                    window: hwnd as isize,
                });
                0
            }
            WM_LBUTTONUP => {
                push_event(UiEvent::MouseUp {
                    window: hwnd as isize,
                });
                0
            }
            WM_MOUSEWHEEL => {
                let mut point = POINT {
                    x: (lparam & 0xFFFF) as i16 as i32,
                    y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
                };
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point);
                let delta = i32::from((wparam >> 16) as i16);
                push_event(UiEvent::Wheel {
                    window: hwnd as isize,
                    steps: if delta > 0 { 1 } else { -1 },
                    x: point.x,
                    y: point.y,
                });
                0
            }
            WM_MOVE => {
                // 66033
                if EDITOR_WINDOW.get() == hwnd as isize && IsIconic(hwnd) == 0 {
                    let mut area: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut area);
                    set_editor_origin((area.left, area.top));
                }
                move_followers(hwnd);
                0
            }
            // 63124
            WM_NCHITTEST if DRAGGABLE.get() == hwnd as isize => HTCAPTION as LRESULT,
            WM_SETCURSOR if WAIT_WINDOW.get() == hwnd as isize => {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_WAIT));
                1
            }
            WM_ACTIVATE => {
                if wparam & 0xFFFF == 0 {
                    remember_focus(hwnd);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETFOCUS => {
                // Afterwards: a click or SetFocus that made the window active
                // still gives the keyboard to its own control.
                PostMessageW(hwnd, FOCUS_CONTROL, 0, 0);
                0
            }
            FOCUS_CONTROL => {
                // Not a window that waits for a dialog.
                let blocked = active_modal_window().is_some_and(|active| active != hwnd);
                if GetFocus() == hwnd && !blocked {
                    focus_control(hwnd);
                }
                0
            }
            WM_ERASEBKGND => erase_background(hwnd, wparam as HDC),
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                handle_ctlcolor(msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

thread_local! {
    /// The input with the keyboard and its text at that moment.
    static FIELD_TEXT: RefCell<(isize, String)> = RefCell::default();
}

/// AutoIt reports nothing when a control gets or loses the keyboard, except an
/// input that is left with another text (EN_KILLFOCUS here).
fn is_focus_change(control: HWND, code: u16) -> bool {
    match code {
        0x0100 => {
            let text = unsafe { window_text(control) };
            FIELD_TEXT.set((control as isize, text));
            true
        }
        0x0200 => {
            let (field, before) = FIELD_TEXT.take();
            field != control as isize || before == unsafe { window_text(control) }
        }
        // CBN_SETFOCUS, CBN_KILLFOCUS, BN_SETFOCUS, BN_KILLFOCUS
        3 | 4 | 6 | 7 => true,
        _ => false,
    }
}

const FOCUS_CONTROL: u32 = 0x8001; // WM_APP + 1

thread_local! {
    /// The control that had the keyboard when the window was left, by window.
    static LAST_FOCUS: RefCell<HashMap<isize, isize>> = RefCell::default();
}

unsafe fn remember_focus(form: HWND) {
    let control = unsafe { GetFocus() };
    if !control.is_null() && unsafe { IsChild(form, control) } != 0 {
        keep_focus(form, control);
    }
}

/// `control` gets the keyboard when the window becomes active.
pub(crate) fn keep_focus(form: HWND, control: HWND) {
    LAST_FOCUS.with_borrow_mut(|focus| focus.insert(form as isize, control as isize));
}

/// A window of the original always has a control with the keyboard: the one it
/// had before, or the first that Tab can reach.
unsafe fn focus_control(form: HWND) {
    let last = LAST_FOCUS.with_borrow(|focus| focus.get(&(form as isize)).copied());
    let last = last
        .map(|control| control as HWND)
        .filter(|&control| unsafe {
            IsChild(form, control) != 0
                && IsWindowVisible(control) != 0
                && IsWindowEnabled(control) != 0
        });
    unsafe {
        let control = last.unwrap_or_else(|| GetNextDlgTabItem(form, std::ptr::null_mut(), 0));
        if control.is_null() {
            return;
        }
        SetFocus(control);
        make_default(control);
    }
}

/// Like the dialog manager: a plain button with the keyboard gets the frame of
/// the default button. Enter presses only such a button.
unsafe fn make_default(control: HWND) {
    unsafe {
        if SendMessageW(control, WM_GETDLGCODE, 0, 0) as u32 & DLGC_UNDEFPUSHBUTTON != 0 {
            SendMessageW(control, BM_SETSTYLE, 1 /* BS_DEFPUSHBUTTON */, 1);
        }
    }
}

/// `IsDialogMessageW`. When Tab comes back to a button that kept its frame
/// during a mouse click elsewhere, Windows takes the frame away.
pub(super) unsafe fn dialog_message(window: HWND, message: &MSG) -> bool {
    unsafe {
        let handled = IsDialogMessageW(window, message) != 0;
        let control = GetFocus();
        if handled && !control.is_null() {
            make_default(control);
        }
        handled
    }
}

/// Put `form` at `offset` from the corner of `leader` and keep it there when
/// that window moves (`WM_MOVE` 66033).
pub(crate) fn follow(form: &NativeForm, leader: HWND, (dx, dy): (i32, i32)) {
    FOLLOWERS.with_borrow_mut(|followers| {
        followers.retain(|&(window, ..)| unsafe { IsWindow(window as HWND) } != 0);
        followers.push((form.hwnd as isize, leader as isize, dx, dy));
    });
    move_followers(leader);
}

pub(super) fn move_followers(leader: HWND) {
    let followers = FOLLOWERS.with_borrow(Clone::clone);
    for (window, _, dx, dy) in followers {
        if !FOLLOWERS.with_borrow(|all| all.contains(&(window, leader as isize, dx, dy))) {
            continue;
        }
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            let mut area: RECT = std::mem::zeroed();
            GetWindowRect(leader, &mut area);
            let (x, y) = (area.left + dx, area.top + dy);
            SetWindowPos(window as HWND, std::ptr::null_mut(), x, y, 0, 0, flags);
        }
    }
}

/// `form` can be dragged at any place without a control (`WM_NCHITTEST` 63124).
pub(crate) fn drag_anywhere(form: &NativeForm) {
    DRAGGABLE.set(form.hwnd as isize);
}

pub(super) unsafe extern "system" fn drag_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        // Forget the subclass entry and restore the original proc before the
        // window goes away (otherwise the map leaks a stale HWND/WNDPROC pair
        // and a reused handle could dispatch into the wrong proc).
        let original = DRAG_PROCS.with(|procs| procs.borrow_mut().remove(&(hwnd as isize)));
        return match original.filter(|addr| *addr != 0) {
            Some(proc_addr) => {
                let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                    unsafe { std::mem::transmute(proc_addr) };
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_addr);
                    CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam)
                }
            }
            None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        };
    }
    if msg == 0x0201
    /* WM_LBUTTONDOWN */
    {
        unsafe {
            let parent = GetParent(hwnd);
            ReleaseCapture();
            SendMessageW(parent, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
        }
        return 0;
    }
    let original = DRAG_PROCS.with(|procs| procs.borrow().get(&(hwnd as isize)).copied());
    match original {
        Some(proc_addr) if proc_addr != 0 => {
            let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                unsafe { std::mem::transmute(proc_addr) };
            unsafe { CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub(super) unsafe extern "system" fn listview_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let original = LISTVIEW_PROCS.with(|procs| procs.borrow_mut().remove(&(hwnd as isize)));
        LISTVIEW_COLORS.with(|colors| {
            colors.borrow_mut().remove(&(hwnd as isize));
        });
        list_order::unregister(hwnd);
        strong_rows::remove(hwnd);
        let icon_state = LISTVIEW_ICONS.with(|icons| icons.borrow_mut().remove(&(hwnd as isize)));
        let result = if let Some(proc_addr) = original.filter(|addr| *addr != 0) {
            let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                unsafe { std::mem::transmute(proc_addr) };
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_addr);
                CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam)
            }
        } else {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        };
        if let Some(state) = icon_state {
            if state.image_list != 0 {
                unsafe {
                    ImageList_Destroy(state.image_list);
                }
            }
        }
        return result;
    }
    let original = LISTVIEW_PROCS.with(|procs| procs.borrow().get(&(hwnd as isize)).copied());
    match original {
        Some(proc_addr) if proc_addr != 0 => {
            let proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                unsafe { std::mem::transmute(proc_addr) };
            unsafe { CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
