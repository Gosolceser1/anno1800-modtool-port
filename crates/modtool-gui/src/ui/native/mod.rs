//! Raw Win32 native control layer (100% Rust, `windows-sys` FFI).

mod combo;
mod create;
mod images;
mod list_view;
mod menus;
mod message;
mod modal;
mod paint;
mod tabs;
mod tips;
mod window;

pub use create::*;
use list_view::*;
pub use message::*;
pub use modal::*;
use paint::*;
use tabs::*;
use tips::*;
pub(crate) use window::*;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{LazyLock, Once};

use image::RgbaImage;
use windows_sys::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAP, BitBlt, CreateCompatibleDC, CreateFontW, CreateSolidBrush, DC_BRUSH, DEFAULT_CHARSET,
    DeleteDC, DeleteObject, FillRect, GetDC, GetDeviceCaps, GetObjectW, GetStockObject,
    GetSysColorBrush, HBITMAP, HBRUSH, HDC, HFONT, HGDIOBJ, InvalidateRect, LOGPIXELSY, NULL_BRUSH,
    PROOF_QUALITY, ReleaseDC, SRCCOPY, SelectObject, SetBkColor, SetBkMode, SetDCBrushColor,
    SetTextColor, UpdateWindow, WHITE_BRUSH,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    CBEM_INSERTITEMW, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, COMBOBOXEXITEMW, HIMAGELIST, ICC_LISTVIEW_CLASSES, ICC_USEREX_CLASSES,
    ICC_WIN95_CLASSES, ILC_COLOR32, ILC_MASK, INITCOMMONCONTROLSEX, ImageList_Add,
    ImageList_Create, ImageList_Destroy, ImageList_GetImageCount, InitCommonControlsEx, LVCF_TEXT,
    LVCF_WIDTH, LVCOLUMNW, LVIF_IMAGE, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_DELETEITEM,
    LVM_ENSUREVISIBLE, LVM_GETCOLUMNWIDTH, LVM_GETITEMCOUNT, LVM_GETITEMW, LVM_GETNEXTITEM,
    LVM_GETSTRINGWIDTHW, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETBKCOLOR, LVM_SETCOLUMNWIDTH,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMSTATE, LVM_SETITEMTEXTW,
    LVM_SETITEMW, LVM_SETTEXTBKCOLOR, LVN_COLUMNCLICK, LVNI_SELECTED, LVSIL_SMALL, NM_CUSTOMDRAW,
    NMCUSTOMDRAW, NMHDR, NMLISTVIEW, NMLVCUSTOMDRAW, TCIF_TEXT, TCITEMW, TCM_GETCURSEL,
    TCM_GETITEMRECT, TCM_INSERTITEMW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_GETTOOLINFOW,
    TTM_SETMAXTIPWIDTH, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW, UDM_SETBUDDY,
    UDM_SETRANGE32,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetFocus, VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BM_GETIMAGE, CallWindowProcW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, DispatchMessageW, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA,
    GWLP_WNDPROC, GetAncestor, GetClassNameW, GetClientRect, GetCursorPos, GetMenuItemInfoW,
    GetParent, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, HMENU, HTCAPTION, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_WAIT,
    IDI_APPLICATION, IsDialogMessageW, IsIconic, IsWindow, IsWindowVisible, KillTimer, LWA_ALPHA,
    LWA_COLORKEY, LoadCursorW, LoadIconW, MENUITEMINFOW, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    MIIM_BITMAP, MSG, MessageBoxW, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    RegisterClassExW, STM_GETIMAGE, SW_HIDE, SW_SHOW, SW_SHOWMINIMIZED, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetMenuItemInfoW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONUP, WM_MOUSEWHEEL, WM_MOVE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NOTIFY,
    WM_QUIT, WM_SETCURSOR, WM_SETFONT, WM_SETTEXT, WNDCLASSEXW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};

use crate::program::resources::Resources;
use crate::ui::form::{
    ControlSpec, Kind, Lang, MenuSpec, WindowSpec, listview_exstyle, native_exstyle, native_style,
};
use crate::ui::list_order;
use crate::ui::pictures::{self, Picture};
use crate::ui::strong_rows;

/// `WM_CTLCOLOR*` background state. The foreground colour lives in
/// [`PaintInfo::fg`] and can be changed at runtime with
/// [`NativeForm::set_fg_color_var`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintBg {
    /// Explicit `GUICtrlSetBkColor` / `GUICtrlSetDefBkColor` colour.
    Solid(u32),
    /// `$GUI_BKCOLOR_TRANSPARENT` (or an uncoloured label/checkbox/radio).
    Transparent,
    /// No explicit colour: native button face / white edit field.
    Default,
}

#[derive(Debug, Clone, Copy)]
pub struct PaintInfo {
    pub kind: Kind,
    pub fg: Option<COLORREF>,
    pub bg: PaintBg,
    /// Owning top-level form HWND (cleaned when the form is destroyed).
    pub form: isize,
}

thread_local! {
    static PAINT: RefCell<HashMap<isize, PaintInfo>> = RefCell::new(HashMap::new());
    /// Background colour of the open windows.
    static BACKGROUNDS: RefCell<HashMap<isize, u32>> = RefCell::new(HashMap::new());
}

thread_local! {
    static TIP_TOOLS: RefCell<HashMap<isize, TipTool>> = RefCell::new(HashMap::new());
}

thread_local! {
    static LISTVIEW_COLORS: RefCell<HashMap<isize, ListViewColorState>> =
        RefCell::new(HashMap::new());
    static LISTVIEW_ICONS: RefCell<HashMap<isize, ListViewIconState>> =
        RefCell::new(HashMap::new());
    /// Original window procedures of the subclassed `SysListView32` controls.
    static LISTVIEW_PROCS: RefCell<HashMap<isize, isize>> = RefCell::new(HashMap::new());
}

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

/// `$G_GUI_W` and `$G_GUI_H`
const EDITOR_SIZE: (i32, i32) = (1600, 692);

thread_local! {
    static EVENTS: RefCell<Vec<UiEvent>> = const { RefCell::new(Vec::new()) };
    /// Amount inputs whose font follows the length of the number.
    static AMOUNT_INPUTS: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static FONTS: RefCell<HashMap<(u32, u16, String, u8), isize>> = RefCell::new(HashMap::new());
    /// The last created editor window.
    static EDITOR_WINDOW: Cell<isize> = const { Cell::new(0) };
    /// Windows that move with another one: `(window, moves with, dx, dy)`.
    static FOLLOWERS: RefCell<Vec<(isize, isize, i32, i32)>> = const { RefCell::new(Vec::new()) };
    /// A window that can be dragged at any free place.
    static DRAGGABLE: Cell<isize> = const { Cell::new(0) };
    /// Windows that take care of their own events.
    static HANDLERS: RefCell<HashMap<isize, fn(UiEvent)>> = RefCell::new(HashMap::new());
    /// `$G_GUI_X` / `$G_GUI_Y`
    static EDITOR_ORIGIN: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// Window with the busy cursor, or 0.
    static WAIT_WINDOW: Cell<isize> = const { Cell::new(0) };
    /// `$LBAPPTITLE` of the open editor, where `status` writes.
    static STATUS_LABEL: Cell<isize> = const { Cell::new(0) };
    /// Resources and language of the last created form, for `message_box`.
    static MESSAGE_CONTEXT: RefCell<Option<(Resources, Lang)>> = const { RefCell::new(None) };
    /// Active modal window stack for this thread (top = active dialog). Nested
    /// dialogs push on top; input addressed outside the top window's hierarchy
    /// is ignored while a scope is active (no parent-input bleed).
    static MODAL_STACK: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

fn push_event(event: UiEvent) {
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

fn handler_of(window: HWND) -> Option<fn(UiEvent)> {
    let window = unsafe { GetAncestor(window, GA_ROOT) } as isize;
    HANDLERS.with_borrow(|handlers| handlers.get(&window).copied())
}

pub(crate) fn rgb_to_colorref(rgb: u32) -> COLORREF {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

fn colorref_to_rgb(color: COLORREF) -> u32 {
    ((color & 0xFF) << 16) | (color & 0xFF00) | ((color >> 16) & 0xFF)
}

/// UTF-16 buffer with a terminating NUL.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
    }
}

fn class_name_wide(name: &str) -> Vec<u16> {
    wide(name)
}

/// `EM_SETSEL` / `EM_GETSEL` (single-line EDIT caret/selection messages).
const EM_SETSEL: u32 = 0x00B1;
const EM_GETSEL: u32 = 0x00B0;

fn hwnd_class_equals(hwnd: HWND, expected: &str) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let mut class = [0u16; 32];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if len <= 0 {
        return false;
    }
    String::from_utf16_lossy(&class[..len as usize]).eq_ignore_ascii_case(expected)
}

/// `INPUTPOS1($GUI)` (AutoIt 74800–74803: `ControlFocus($GUI, "", $INAME)` +
/// `ControlSend($GUI, "", $INAME, "{HOME}")`): focus a real EDIT control and
/// move its caret/selection to position 0.
///
/// AutoIt simulated a `{HOME}` key press through `ControlSend`; the port does
/// not inject keyboard input. It calls `SetFocus(hwnd)` and then
/// `EM_SETSEL(0, 0)` on the EDIT control, reading `EM_GETSEL` back to verify
/// that the caret is at position 0. Returns `false` for null/destroyed/
/// disabled/non-EDIT windows or when focus could not be acquired (for example
/// an inactive window).
pub fn focus_control_home(hwnd: HWND) -> bool {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return false;
    }
    if !hwnd_class_equals(hwnd, "Edit") {
        return false;
    }
    if unsafe { IsWindowEnabled(hwnd) } == 0 {
        return false;
    }
    unsafe {
        SetFocus(hwnd);
        if GetFocus() != hwnd {
            return false;
        }
        SendMessageW(hwnd, EM_SETSEL, 0, 0);
        let selection = SendMessageW(hwnd, EM_GETSEL, 0, 0) as usize;
        (selection & 0xFFFF) == 0 && ((selection >> 16) & 0xFFFF) == 0
    }
}

/// `EM_GETSEL` `(start, end)` of an EDIT control (test/evidence helper for
/// [`focus_control_home`]).
pub fn edit_selection(hwnd: HWND) -> Option<(u16, u16)> {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 || !hwnd_class_equals(hwnd, "Edit") {
        return None;
    }
    let selection = unsafe { SendMessageW(hwnd, EM_GETSEL, 0, 0) } as usize;
    Some((
        (selection & 0xFFFF) as u16,
        ((selection >> 16) & 0xFFFF) as u16,
    ))
}

thread_local! {
    static DRAG_PROCS: RefCell<HashMap<isize, isize>> = RefCell::new(HashMap::new());
}

/// Off-screen position used when `MODTOOL_OFFSCREEN_UI` is active: far
/// outside any single-monitor virtual desktop so the window never covers the
/// interactive desktop while remaining a normal visible Win32 window
/// (`IsWindowVisible` / `is_visible_var` keep their production semantics).
const OFFSCREEN_X: i32 = -32000;
const OFFSCREEN_Y: i32 = -32000;

/// Whether `cargo test` / evidence runs are configured to keep every native
/// form off-screen (`MODTOOL_OFFSCREEN_UI=1`).
///
/// The GUI suite creates real Win32 forms; without this switch a test run (or
/// several concurrent agents' runs) pops visible 1600×692 editor windows over
/// the user's desktop and over the original AutoIt ModTool instance being
/// observed. Off-screen windows are shown with `SW_SHOWNOACTIVATE`, never
/// moved to the foreground, and never steal focus; all visibility, control and
/// layout semantics stay identical for the tests. Read once per process; set
/// the variable before launching the test binary.
pub fn offscreen_ui_enabled() -> bool {
    use std::sync::OnceLock;
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("MODTOOL_OFFSCREEN_UI")
            .map(|value| {
                let value = value.trim();
                !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
            })
            .unwrap_or(false)
    })
}

/// Show a form off-screen without activating it (test-safe presentation).
///
/// Windows that already sit in the off-screen band (e.g. dialogs owned by and
/// centred/offset on an off-screen owner) keep their computed position so
/// owner-relative geometry tests still observe the exact source offsets; only
/// on-screen windows are parked at [`OFFSCREEN_X`]/[`OFFSCREEN_Y`].
fn show_offscreen(hwnd: HWND) {
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) != 0
            && rect.left > OFFSCREEN_X + 1000
            && rect.top > OFFSCREEN_Y + 1000
        {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                OFFSCREEN_X,
                OFFSCREEN_Y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            );
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// A live native form: window handle, real Win32 child controls and native
/// popup menus.
pub struct NativeForm {
    pub hwnd: HWND,
    pub specs: &'static [ControlSpec],
    pub menus: &'static [MenuSpec],
    pub lang: Lang,
    pub controls: Vec<Option<HWND>>,
    pub menu_handles: Vec<usize>,
    /// Menu item var -> command id.
    pub menu_items: HashMap<&'static str, u32>,
    tabs: Vec<TabState>,
    control_page: Vec<Option<(usize, usize)>>,
    tooltip: HWND,
    hinstance: HINSTANCE,
    pub background: u32,
    /// What the picture controls and buttons show, by control.
    pictures: RefCell<HashMap<isize, Picture>>,
    /// Pictures of menu items by command id.
    menu_pictures: RefCell<HashMap<u32, Picture>>,
}

impl NativeForm {
    /// The kind of the control with Win32 id `id` (uses the spec index).
    pub fn kind_by_control_id(&self, id: u32) -> Option<Kind> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.kind)
    }

    /// The control variable (`$BTICON`, ...) for a Win32 control id; ids are
    /// `CONTROL_ID_BASE + spec index` in AutoIt creation order.
    pub fn var_by_control_id(&self, id: u32) -> Option<&'static str> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.var)
    }

    pub fn instance_by_control_id(&self, id: u32) -> Option<&'static str> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.instance)
    }

    /// The Win32 control id for a variable (first active instance).
    pub fn control_id_for_var(&self, var: &str) -> Option<u32> {
        self.specs
            .iter()
            .enumerate()
            .find(|(index, spec)| {
                spec.var == var && self.controls.get(*index).is_some_and(|hwnd| hwnd.is_some())
            })
            .map(|(index, _)| CONTROL_ID_BASE + index as u32)
    }

    /// The AutoIt control variable for a real Win32 child window (reverse of
    /// [`Self::hwnd_by_var`]); used for WM_CONTEXTMENU dispatch.
    pub fn var_by_hwnd(&self, hwnd: HWND) -> Option<&'static str> {
        self.specs.iter().enumerate().find_map(|(index, spec)| {
            if self.controls.get(index).copied().flatten() == Some(hwnd) {
                Some(spec.var)
            } else {
                None
            }
        })
    }

    /// Show/hide, enable/disable and repaint a control by `$VAR` or instance.
    pub fn hwnd_by_var(&self, var: &str) -> Option<HWND> {
        // A variable can occur twice when the source has a conditional pair
        // (`$IGUID` Input if $G_MANUAL_GUID = 1, else Button). Only the active
        // instance has a window; skip inactive slots.
        for (index, spec) in self.specs.iter().enumerate() {
            if spec.var == var {
                if let Some(Some(hwnd)) = self.controls.get(index) {
                    return Some(*hwnd);
                }
            }
        }
        self.hwnd_by_instance(var)
    }

    pub fn hwnd_by_instance(&self, instance: &str) -> Option<HWND> {
        let (index, _) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.instance == instance)?;
        self.controls.get(index).copied().flatten()
    }

    pub fn set_text(&self, var: &str, text: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            // Rewriting the same text would raise EN_CHANGE again, and the
            // change handlers write their values back: an endless loop.
            if unsafe { window_text(hwnd) } == text {
                return;
            }
            let buffer = wide(text);
            unsafe {
                SendMessageW(hwnd, WM_SETTEXT, 0, buffer.as_ptr() as isize);
            }
        }
    }

    /// Draw a changed control now, before the next message is handled.
    pub fn repaint(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                windows_sys::Win32::Graphics::Gdi::UpdateWindow(hwnd);
            }
        }
    }

    pub fn text(&self, var: &str) -> String {
        match self.hwnd_by_var(var) {
            Some(hwnd) => unsafe { window_text(hwnd) },
            None => String::new(),
        }
    }

    pub fn is_visible_var(&self, var: &str) -> bool {
        self.hwnd_by_var(var)
            .is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) != 0 })
    }

    pub fn is_enabled_var(&self, var: &str) -> bool {
        self.hwnd_by_var(var)
            .is_some_and(|hwnd| unsafe { IsWindowEnabled(hwnd) != 0 })
    }

    pub fn set_visible(&self, instance: &str, visible: bool) {
        if let Some(hwnd) = self.hwnd_by_instance(instance) {
            unsafe {
                ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    pub fn set_visible_var(&self, var: &str, visible: bool) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }

    pub fn set_enabled_var(&self, var: &str, enabled: bool) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                EnableWindow(hwnd, i32::from(enabled));
            }
        }
    }

    pub fn set_focus_var(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SetFocus(hwnd);
            }
        }
    }

    /// `INPUTPOS1($GUI)` (AutoIt 74800–74803): focus the control with
    /// `instance` (e.g. `"I0171"`, the `$INAME` EDIT of the Product form) and
    /// move its caret to position 0 via [`focus_control_home`]. Returns
    /// `false` for unknown/inactive instances, non-EDIT controls or when focus
    /// cannot be acquired.
    pub fn focus_and_home(&self, instance: &str) -> bool {
        self.hwnd_by_instance(instance)
            .is_some_and(focus_control_home)
    }

    pub fn set_bk_color_var(&self, var: &str, rgb: Option<u32>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let bg = rgb.map_or(PaintBg::Default, PaintBg::Solid);
        let changed = PAINT.with(|paint| {
            let mut paint = paint.borrow_mut();
            let info = paint.get_mut(&(hwnd as isize));
            info.is_some_and(|info| std::mem::replace(&mut info.bg, bg) != bg)
        });
        if changed {
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
        }
    }

    /// `GUICtrlSetColor`: change a control's text foreground colour after
    /// creation (`0x00RRGGBB`, the same RGB convention as
    /// [`Self::set_bk_color_var`]). The stored `COLORREF` is applied by the
    /// form's `WM_CTLCOLORSTATIC` / `WM_CTLCOLOREDIT` / `WM_CTLCOLORLISTBOX` /
    /// `WM_CTLCOLORBTN` handler, and the control is invalidated immediately.
    /// `None` restores the native default (no explicit foreground colour).
    pub fn set_fg_color_var(&self, var: &str, rgb: Option<u32>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let fg = rgb.map(rgb_to_colorref);
        PAINT.with(|paint| {
            if let Some(info) = paint.borrow_mut().get_mut(&(hwnd as isize)) {
                info.fg = fg;
            }
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 1);
        }
    }

    /// Effective text foreground colour (`0x00RRGGBB`) of a control after
    /// [`Self::set_fg_color_var`] / creation-time `ControlSpec::fg`, or
    /// `None` when the native default applies.
    pub fn fg_color_var(&self, var: &str) -> Option<u32> {
        let hwnd = self.hwnd_by_var(var)?;
        PAINT.with(|paint| {
            paint
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|info| info.fg)
                .map(colorref_to_rgb)
        })
    }

    /// `GUICtrlSetState($ctrl, $GUI_UNCHECKED / $GUI_CHECKED /
    /// $GUI_INDETERMINATE)` for checkboxes, radio buttons and tri-state
    /// (`BS_AUTO3STATE`/`BS_3STATE`) boxes via `BM_SETCHECK`: `0` =
    /// unchecked (`BST_UNCHECKED`), `1` = checked (`BST_CHECKED`), `2` =
    /// indeterminate (`BST_INDETERMINATE`).
    pub fn set_check_state(&self, var: &str, state: u8) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, 0x00F1 /* BM_SETCHECK */, usize::from(state), 0);
            }
        }
    }

    /// `BM_GETCHECK` state of a check/radio/tri-state button: `0` unchecked,
    /// `1` checked, `2` indeterminate (a `BS_AUTO3STATE` box cycles
    /// `0 → 1 → 2 → 0` on real clicks).
    pub fn check_state(&self, var: &str) -> u8 {
        match self.hwnd_by_var(var) {
            Some(hwnd) => unsafe {
                SendMessageW(hwnd, 0x00F0 /* BM_GETCHECK */, 0, 0) as u8
            },
            None => 0,
        }
    }

    /// `GUICtrlSetState($ctrl, $GUI_CHECKED / $GUI_UNCHECKED)` for checkboxes
    /// and radio buttons (state `1` / `0`; see [`Self::set_check_state`] for
    /// the tri-state value `2`).
    pub fn set_checked(&self, var: &str, checked: bool) {
        self.set_check_state(var, u8::from(checked));
    }

    /// `true` for checked (`1`) and indeterminate (`2`) buttons, matching the
    /// previous `BM_GETCHECK != 0` behaviour.
    pub fn is_checked(&self, var: &str) -> bool {
        self.check_state(var) != 0
    }

    /// Active control of `var` plus its spec (skips inactive conditional
    /// duplicates, like [`Self::hwnd_by_var`]).
    /// Pixel size of a control (`ControlGetPos`).
    pub fn control_size(&self, var: &str) -> Option<(u32, u32)> {
        let (_, hwnd) = self.active_control(var)?;
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(hwnd, &mut rect) };
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        (size.0 > 0 && size.1 > 0).then_some((size.0 as u32, size.1 as u32))
    }

    fn active_control(&self, var: &str) -> Option<(&ControlSpec, HWND)> {
        for (index, spec) in self.specs.iter().enumerate() {
            if spec.var == var
                && let Some(Some(hwnd)) = self.controls.get(index)
            {
                return Some((spec, *hwnd));
            }
        }
        // Buttons made in a loop have no variable of their own.
        self.specs
            .iter()
            .position(|spec| spec.instance == var)
            .and_then(|index| Some((&self.specs[index], (*self.controls.get(index)?)?)))
    }

    /// Cost and maintenance amounts of the building editors: the font follows
    /// the length of the number (45268-45282).
    pub fn fit_amount_fonts(&self) {
        let inputs = (1..=6)
            .map(|index| format!("$IAMOUNT{index}"))
            .chain((1..=2).map(|index| format!("$IMAINTENANCEAMOUNT{index}")));
        for var in inputs {
            if let Some(hwnd) = self.hwnd_by_var(&var) {
                AMOUNT_INPUTS.with(|inputs| inputs.borrow_mut().insert(hwnd as isize));
            }
        }
    }

    // ---- updown ---------------------------------------------------------

    pub fn updown(&self) -> Option<HWND> {
        self.specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.kind == Kind::Updown)
            .and_then(|(index, _)| self.controls.get(index).copied().flatten())
    }

    // ---- window commands -------------------------------------------------

    pub fn show(&self) {
        if offscreen_ui_enabled() {
            show_offscreen(self.hwnd);
            return;
        }
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            UpdateWindow(self.hwnd);
            SetForegroundWindow(self.hwnd);
        }
    }

    /// `GUISetState(@SW_HIDE, $FACTORYEXGUI)`.
    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn minimize(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWMINIMIZED);
        }
    }

    pub fn enable(&self, enabled: bool) {
        unsafe {
            EnableWindow(self.hwnd, i32::from(enabled));
        }
    }

    pub fn close(&self) {
        if self.hwnd.is_null() || unsafe { IsWindow(self.hwnd) } == 0 {
            return;
        }
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }

    pub fn is_enabled(&self) -> bool {
        unsafe { IsWindowEnabled(self.hwnd) != 0 }
    }

    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(self.hwnd) != 0 }
    }

    /// Move/resize a control (used by the prompt dialog etc.).
    pub fn set_rect(&self, hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    pub fn foreground(&self) {
        if offscreen_ui_enabled() {
            return;
        }
        unsafe {
            SetForegroundWindow(self.hwnd);
        }
    }

    /// `WinSetOnTop($hWnd, "", $flag)`: sets or clears the topmost z-order
    /// band with `SetWindowPos(HWND_TOPMOST / HWND_NOTOPMOST)` without moving,
    /// resizing or activating the window. `SWP_NOOWNERZORDER` keeps the
    /// owner's z-order untouched and makes `WS_EX_TOPMOST` update immediately
    /// even while the window is still hidden (never shown).
    pub fn set_topmost(&self, topmost: bool) {
        if !self.is_alive() {
            return;
        }
        unsafe {
            SetWindowPos(
                self.hwnd,
                if topmost {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn move_to(&self, x: i32, y: i32) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe { SetWindowPos(self.hwnd, std::ptr::null_mut(), x, y, 0, 0, flags) };
    }

    /// Whether the form currently has `WS_EX_TOPMOST` set (after
    /// [`Self::set_topmost`](Self::set_topmost)).
    pub fn is_topmost(&self) -> bool {
        if self.hwnd.is_null() {
            return false;
        }
        unsafe { (GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST) != 0 }
    }
}

impl Drop for NativeForm {
    fn drop(&mut self) {
        // Release any thread-local bookkeeping owned by this form/its controls
        // before its windows are destroyed (subclassed controls and the form
        // wnd_proc also clean up on WM_NCDESTROY/WM_DESTROY; this covers forms
        // whose owner already destroyed their HWND, e.g. an owned dialog that
        // is dropped after its owner).
        let form = self.hwnd as isize;
        for control in self.controls.iter().flatten() {
            let key = *control as isize;
            clear_listview_colors(*control);
            drop_listview_icon_list(*control, true);
            clear_tip_tool(*control);
            PAINT.with(|paint| {
                paint.borrow_mut().remove(&key);
            });
            DRAG_PROCS.with(|procs| {
                procs.borrow_mut().remove(&key);
            });
        }
        PAINT.with(|paint| {
            paint.borrow_mut().remove(&form);
        });
        MODAL_STACK.with(|stack| {
            stack.borrow_mut().retain(|&h| h != form);
        });
        unsafe {
            for handle in &self.menu_handles {
                if *handle != 0 {
                    let _ = DestroyMenu(*handle as HMENU);
                }
            }
            // The tooltip is owned by the form and is destroyed automatically
            // with it: guard against a stale handle when an owner destroyed
            // this form already (no double-destroy / handle reuse).
            if !self.tooltip.is_null() && IsWindow(self.tooltip) != 0 {
                DestroyWindow(self.tooltip);
            }
            if !self.hwnd.is_null() && IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

/// `GUICtrlSetFont`. The height in pixels is rounded down as in AutoIt: 20 pt
/// is 26 px and 11 pt is 14 px at 96 DPI. All windows share the fonts.
pub(crate) fn font(pt: f32, weight: u16, face: &str) -> HFONT {
    font_of(pt, weight, face, DEFAULT_CHARSET)
}

/// Without the font `face`, Windows chooses another one, which depends on the
/// character set.
pub(crate) fn font_of(pt: f32, weight: u16, face: &str, charset: u8) -> HFONT {
    FONTS.with_borrow_mut(|fonts| {
        let key = (pt.to_bits(), weight, face.to_owned(), charset);
        *fonts.entry(key).or_insert_with(|| unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
            ReleaseDC(std::ptr::null_mut(), screen);
            let height = -((pt * dpi as f32 / 72.0) as i32);
            let face = wide(face);
            let (width, escapement, orientation) = (0, 0, 0);
            let (italic, underline, strikeout) = (0, 0, 0);
            let (precision, clipping, pitch) = (0, 0, 0);
            CreateFontW(
                height,
                width,
                escapement,
                orientation,
                weight.into(),
                italic,
                underline,
                strikeout,
                charset.into(),
                precision,
                clipping,
                PROOF_QUALITY.into(),
                pitch,
                face.as_ptr(),
            ) as isize
        })
    }) as HFONT
}

/// `EN_UPDATE` of a cost or maintenance amount (45268-45282): long numbers
/// get a smaller font.
unsafe fn fit_amount_font(input: HWND) {
    if !AMOUNT_INPUTS.with(|inputs| inputs.borrow().contains(&(input as isize))) {
        return;
    }
    let length =
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(input) };
    let pt = match length {
        0..=4 => 12.0,
        5 => 10.0,
        _ => 8.0,
    };
    let font = font(pt, 800, "Bookman Old Style");
    unsafe { SendMessageW(input, WM_SETFONT, font as usize, 1) };
}

/// Control IDs are derived from the spec index (creation order) so tests and
/// UI Automation can map a control ID back to the AutoIt instance.
pub const CONTROL_ID_BASE: u32 = 1000;
pub const MENU_ID_BASE: u32 = 20000;

/// Direct Win32 inspection helpers used by the headless evidence tests.
pub mod inspect {
    use super::*;
    use windows_sys::Win32::Foundation::RECT as WRECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GWL_STYLE, GetClassNameW, GetDlgCtrlID, GetWindowLongPtrW,
        GetWindowRect as GetRect,
    };

    /// `(hwnd, class, control_id, style, rect)` for every child of `parent`.
    pub fn children(parent: HWND) -> Vec<ChildInfo> {
        let mut infos = Vec::new();
        unsafe extern "system" fn callback(child: HWND, lparam: LPARAM) -> i32 {
            let list = unsafe { &mut *(lparam as *mut Vec<ChildInfo>) };
            let mut class = [0u16; 128];
            let len = unsafe { GetClassNameW(child, class.as_mut_ptr(), class.len() as i32) };
            let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            let mut rect: WRECT = unsafe { std::mem::zeroed() };
            unsafe { GetRect(child, &mut rect) };
            list.push(ChildInfo {
                hwnd: child as isize,
                class,
                id: unsafe { GetDlgCtrlID(child) },
                style: unsafe { GetWindowLongPtrW(child, GWL_STYLE) as u32 },
                rect: (
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                ),
            });
            1
        }
        unsafe {
            EnumChildWindows(
                parent,
                Some(callback),
                &mut infos as *mut Vec<ChildInfo> as LPARAM,
            );
        }
        infos
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ChildInfo {
        pub hwnd: isize,
        pub class: String,
        pub id: i32,
        pub style: u32,
        pub rect: (i32, i32, i32, i32),
    }

    /// Number of ListView controls that currently hold per-row colour state
    /// on this thread (tests/evidence helper for cleanup on clear/destroy).
    pub fn colored_listview_count() -> usize {
        LISTVIEW_COLORS.with(|colors| colors.borrow().len())
    }

    /// Number of ListView controls that currently hold a small icon image
    /// list on this thread (tests/evidence helper for cleanup on destroy).
    pub fn icon_listview_count() -> usize {
        LISTVIEW_ICONS.with(|icons| icons.borrow().len())
    }

    /// Number of controls with stored `WM_CTLCOLOR*` paint state on this
    /// thread (tests/evidence helper for form-destroy cleanup).
    pub fn paint_info_count() -> usize {
        PAINT.with(|paint| paint.borrow().len())
    }

    /// Number of live drag-handle subclasses (`$GUI_WS_EX_PARENTDRAG` pictures)
    /// tracked in `DRAG_PROCS` on this thread.
    pub fn drag_subclass_count() -> usize {
        DRAG_PROCS.with(|procs| procs.borrow().len())
    }

    /// Current depth of the thread-local modal window stack ([`ModalScope`]).
    pub fn modal_scope_depth() -> usize {
        MODAL_STACK.with(|stack| stack.borrow().len())
    }

    /// Width and height of a bitmap.
    pub fn bitmap_dimensions(handle: isize) -> Option<(i32, i32)> {
        pictures::size(handle as HBITMAP)
    }

    /// One pixel of a bitmap: red, green, blue, alpha.
    pub fn bitmap_pixel(handle: isize, x: u32, y: u32) -> Option<[u8; 4]> {
        let image = pictures::pixels(handle as HBITMAP)?;
        image.get_pixel_checked(x, y).map(|pixel| pixel.0)
    }

    /// Name and height of the font a control was given. Windows draws with a
    /// substitute if there is no font of that name.
    pub fn font_face(hwnd: HWND) -> Option<(String, i32)> {
        use windows_sys::Win32::Graphics::Gdi::LOGFONTW;
        unsafe {
            let font = SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0) as HGDIOBJ;
            let mut logfont: LOGFONTW = std::mem::zeroed();
            let size = size_of::<LOGFONTW>() as i32;
            if GetObjectW(font, size, (&raw mut logfont).cast()) == 0 {
                return None;
            }
            let name = String::from_utf16_lossy(&logfont.lfFaceName);
            Some((name.trim_end_matches('\0').to_owned(), logfont.lfHeight))
        }
    }
}

/// Post `WM_CLOSE` to a window (used for dialogs owned by the app). No-op for
/// null or already-destroyed windows (avoids posting to a reused handle).
pub fn close_window(hwnd: HWND) {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
}

/// Convenience: wide string pointer for the duration of a call.
pub fn with_wide<T>(text: &str, f: impl FnOnce(*const u16) -> T) -> T {
    let buffer = wide(text);
    f(buffer.as_ptr())
}

/// `$G_GUI_X` / `$G_GUI_Y`: where the editor window is or opens next. The
/// original centres its dialogs on it.
pub fn editor_origin() -> (i32, i32) {
    EDITOR_ORIGIN.get().unwrap_or_else(|| {
        let screen = |metric| unsafe { GetSystemMetrics(metric) };
        (
            (screen(0) - EDITOR_SIZE.0) / 2,
            (screen(1) - EDITOR_SIZE.1) / 2,
        )
    })
}

pub fn set_editor_origin(origin: (i32, i32)) {
    EDITOR_ORIGIN.set(Some(origin));
}

/// `CURSORWAIT` (69833): the busy cursor over a window until this is dropped.
pub struct WaitCursor {
    window_before: isize,
}

impl WaitCursor {
    pub fn over(window: HWND) -> Self {
        unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_WAIT)) };
        Self {
            window_before: WAIT_WINDOW.replace(window as isize),
        }
    }
}

impl Drop for WaitCursor {
    fn drop(&mut self) {
        WAIT_WINDOW.set(self.window_before);
        if self.window_before == 0 {
            unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW)) };
        }
    }
}
