//! Raw Win32 native control layer (100% Rust, `windows-sys` FFI).

mod combo;
mod controls;
mod create;
mod events;
mod images;
pub mod inspect;
mod list_view;
mod menus;
mod message;
mod modal;
mod paint;
mod tabs;
mod tips;
mod window;

pub use create::*;
pub use events::*;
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
    DeleteDC, DeleteObject, FillRect, GetDC, GetDeviceCaps, GetObjectW, GetStockObject, HBITMAP,
    HBRUSH, HDC, HFONT, HGDIOBJ, InvalidateRect, LOGPIXELSY, NULL_BRUSH, PROOF_QUALITY, ReleaseDC,
    SRCCOPY, SelectObject, SetBkColor, SetBkMode, SetDCBrushColor, SetTextColor, UpdateWindow,
    WHITE_BRUSH,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    CBEM_INSERTITEMW, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, COMBOBOXEXITEMW, HIMAGELIST, ICC_LISTVIEW_CLASSES, ICC_USEREX_CLASSES,
    ICC_WIN95_CLASSES, ILC_COLOR24, ILC_COLOR32, ILC_MASK, INITCOMMONCONTROLSEX, ImageList_Add,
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
    AppendMenuW, BM_GETIMAGE, BM_SETSTYLE, CallWindowProcW, CreatePopupMenu, CreateWindowExW,
    DLGC_UNDEFPUSHBUTTON, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, GA_ROOT,
    GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA, GWLP_WNDPROC, GetAncestor, GetClassNameW, GetClientRect,
    GetCursorPos, GetMenuItemInfoW, GetNextDlgTabItem, GetParent, GetSystemMetrics, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, HMENU, HTCAPTION,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_WAIT, IDI_APPLICATION, IsChild, IsDialogMessageW,
    IsIconic, IsWindow, IsWindowVisible, KillTimer, LWA_ALPHA, LWA_COLORKEY, LoadCursorW,
    LoadIconW, MENUITEMINFOW, MF_GRAYED, MF_SEPARATOR, MF_STRING, MIIM_BITMAP, MSG, MessageBoxW,
    MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    RegisterClassExW, STM_GETIMAGE, SW_HIDE, SW_SHOW, SW_SHOWMINIMIZED, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetMenuItemInfoW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WM_ACTIVATE, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU,
    WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_MOVE, WM_NCDESTROY,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NOTIFY, WM_QUIT, WM_SETCURSOR, WM_SETFOCUS, WM_SETFONT,
    WM_SETTEXT, WM_UPDATEUISTATE, WNDCLASSEXW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::program::resources::Resources;
use crate::ui::form::{
    ControlSpec, FontSpec, Kind, Lang, MenuSpec, WS_GROUP, WindowSpec, listview_exstyle,
    native_exstyle, native_style,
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
