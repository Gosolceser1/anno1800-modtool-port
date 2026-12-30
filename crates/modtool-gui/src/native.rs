//! Raw Win32 native control layer (100% Rust, `windows-sys` FFI).
//!
//! Creates every AutoIt form control as a real Win32 window using the class,
//! style, ex-style, rectangle, text, font, colours, bitmap, tooltip and
//! parent from the source-derived [`ControlSpec`] table.  No custom-drawn
//! widgets and no HTML/webview/egui layer is involved: STATIC, BUTTON, EDIT,
//! COMBOBOX, SysListView32, msctls_updown32, native tooltips and HMENU popups.
//!
//! The message handler in this file only translates Win32 notifications into
//! [`UiEvent`] values on a thread-local queue; application logic runs in the
//! main loop in [`crate::app`] (never re-enters the handler while mutating).
//!
//! Dynamic control images ([`NativeForm::set_image_path`],
//! [`NativeForm::set_image_rgba`], [`NativeForm::set_image_rgba_on`]) decode
//! arbitrary BMP/PNG/JPEG/DDS files (DDS through [`crate::icon_ui::decode_image`])
//! or take an RGBA buffer, upload a 32-bit top-down DIB and install it with
//! `STM_SETIMAGE` (`Kind::Pic`) / `BM_SETIMAGE` (`Kind::Button`). The created
//! HBITMAPs are tracked per form: replaced bitmaps and all remaining dynamic
//! bitmaps are `DeleteObject`-ed on replacement / form drop, while static spec
//! bitmaps loaded by `load_image_cached` are never tracked or double-freed.
//! [`inspect::dynamic_image_count`], [`NativeForm::image_bitmap_handle`] and
//! [`NativeForm::image_pixel`] expose bitmap lifetime and DIB contents for
//! tests/evidence.
//!
//! ListView row icons share one `LVSIL_SMALL` `HIMAGELIST` per control
//! (`LISTVIEW_ICONS`): the file-based [`NativeForm::listview_set_item_icon`]
//! and the raw RGBA APIs ([`NativeForm::listview_enable_icon_images`] /
//! [`NativeForm::listview_enable_icons`],
//! [`NativeForm::listview_add_item_icon_rgba`],
//! [`NativeForm::listview_set_item_icon_rgba`],
//! [`NativeForm::listview_set_item_icon_index`]) append to the same list
//! (`_GDIBLENDIMAGES` 43695–43699, `ADDTOIMAGELIST` 43185–43200). Per-GUID
//! icons are composed in `modtool_features::icons` (`IconLibrary::icon_path` /
//! `icon_for_id` + `blend_icon_over_base_files` over `res/icon_empty.bmp`) and
//! then added/indexed here; wiring the editors' ListViews (Item/Product
//! pickers, warehouse grid, icon chooser) to these calls remains an
//! editor-side follow-up.
//!
//! # Modal input routing and owned dialogs (P2 #15)
//!
//! AutoIt's nested `While 1` dialog loops and `GUIGetMsg` are replaced by
//! explicit modal loops that pump Win32 messages and feed [`UiEvent`]s. The
//! runtime enforces the modal contract at the pump level:
//!
//! * [`ModalScope`] is an RAII guard pushing a dialog HWND on a per-thread
//!   modal stack; nested dialogs push on top. [`pump_messages`] and
//!   [`pump_modal_messages`] consult [`active_modal_window`] and
//!   [`should_drop_pump_message`]: keyboard/mouse messages addressed outside
//!   the top modal window's hierarchy (its disabled owner/parent, sibling
//!   forms, ...) are ignored, and input messages addressed to a disabled
//!   window or child of one are always ignored. The parent therefore cannot
//!   receive keyboard input, shortcuts or accelerators while a modal child is
//!   open (no parent-input bleed), and its `UiEvent::Key`s never reach the
//!   modal loop.
//! * [`pump_messages_for`] scopes the classic [`pump_messages`] to one dialog;
//!   [`pump_modal_messages`] is the dialog-aware pump: intercept keys become
//!   [`UiEvent::Key`] without dispatch, while every other key-down goes
//!   through `IsDialogMessageW` (Tab/arrow/default-button/Enter dialog
//!   navigation) and then `TranslateMessage`/`DispatchMessageW` so EDIT and
//!   ComboBox controls stay typable. The old blocking loops keep
//!   `pump_messages` + their local intercept pumps; both now share the
//!   disabled-window filter.
//! * [`ModalParentGuard`] wraps `EnableWindow(parent, FALSE/TRUE)` for modal
//!   loops with an `IsWindow` guard and restores the parent's previous enabled
//!   state on drop (early return/unwind safe).
//! * Owned dialogs close deterministically with their owner:
//!   `DestroyWindow(owner)` destroys owned popups, their `WM_DESTROY` drops
//!   ListView colours/image lists, tooltip registrations and paint state, and
//!   [`NativeForm`]'s `Drop` tolerates an already-destroyed HWND (guarded
//!   `DestroyWindow` for the tooltip/window, no double free, dynamic bitmaps,
//!   menus, `DRAG_PROCS`/`PAINT` entries released). Subclassed drag handles
//!   now release their `DRAG_PROCS` entry on `WM_NCDESTROY`.
//! * **Fixed defect — drag-handle detection**: `form::is_drag_handle` tested
//!   `spec.exstyle_value as u32 & 0x100000`, so the default sentinel `-1`
//!   (`0xFFFF_FFFF`) marked *every* `Kind::Pic` as a `$GUI_WS_EX_PARENTDRAG`
//!   handle: all pictures were subclassed by `drag_proc` (any click dragged
//!   the window via `WM_NCLBUTTONDOWN` and `DRAG_PROCS` grew with every
//!   picture). `create_control` now requires an explicit non-negative exstyle
//!   with the drag bit, so only real frame/title pictures are drag handles.
//!
//! # `INPUTPOS1` (74800–74803)
//!
//! `INPUTPOS1($GUI)` does `ControlFocus($GUI, "", $INAME)` followed by
//! `ControlSend($GUI, "", $INAME, "{HOME}")`. The port does not inject keys:
//! [`NativeForm::focus_and_home`] / [`focus_control_home`] call `SetFocus` on
//! the EDIT control and `EM_SETSEL(0, 0)`, verified through `EM_GETSEL`
//! ([`edit_selection`]).
//!
//! # `SCALEFILETOHBITMAP` (43330–43344) and `LOADGLOBALIMAGES` (43345–43352)
//!
//! [`scale_file_to_hbitmap`] decodes BMP/PNG/JPEG/DDS (DDS through
//! [`crate::icon_ui::decode_image`]), resizes to the requested `(x, y)` with
//! the shared Triangle resize used by the icon scalers (deviation: GDI+
//! `_GDIPLUS_IMAGERESIZE` defaults to HighQualityBicubic at 13153) and returns
//! a 32bpp top-down DIB `HBITMAP`. The handle is tracked in the runtime's dynamic
//! bitmap accounting (`inspect::dynamic_image_count`,
//! `inspect::is_tracked_bitmap`) until [`delete_tracked_bitmap`].
//! [`load_global_image_bitmaps`] builds the six `LOADGLOBALIMAGES` 32×32
//! icons (`GLOBAL_MENU_IMAGE_FILES`) and [`global_menu_bitmap_pairs`] maps
//! `(menu item var, res file)` lists (`SESSION_MENU_BITMAP_FILES`,
//! `BUILD_MENU_BITMAP_FILES`) to `(command id, HBITMAP)` pairs.
//!
//! [`set_menu_item_bitmaps`] wraps `_GUICTRLMENU_SETITEMBMP` (18968–18974,
//! `MENUITEMINFO` `$MIIM_BITMAP` / `BmpItem` through `SetMenuItemInfoW`, by
//! command id; the Win32 check-mark `SetMenuItemBitmaps` API sets
//! `MIIM_CHECKMARKS` instead and is not what the AutoIt helper does).
//! [`NativeForm::show_menu_var_with_bitmaps`] and
//! [`NativeForm::show_menu_at_with_bitmaps`] apply those pairs before
//! `TrackPopupMenu`, then clear the item bitmaps and delete the HBITMAPs after
//! the popup closes (RAII cleanup; the old `show_menu_var`/`show_menu_at` are
//! unchanged). [`NativeForm::menu_item_bitmap`] exposes the current
//! `MIIM_BITMAP` handle for tests/evidence.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::Path;
use std::sync::{LazyLock, Once};

use windows_sys::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, CreateSolidBrush, DIB_RGB_COLORS, DIBSECTION, DeleteDC, DeleteObject, FillRect,
    GetDC, GetDeviceCaps, GetObjectW, GetStockObject, GetSysColorBrush, HBITMAP, HBRUSH, HDC,
    HFONT, HGDIOBJ, InvalidateRect, LOGPIXELSY, NULL_BRUSH, ReleaseDC, SRCCOPY, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    CBEM_INSERTITEMW, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, COMBOBOXEXITEMW, HIMAGELIST, ICC_LISTVIEW_CLASSES, ICC_USEREX_CLASSES,
    ICC_WIN95_CLASSES, ILC_COLOR32, ILC_MASK, INITCOMMONCONTROLSEX, ImageList_Add,
    ImageList_Create, ImageList_Destroy, ImageList_GetImageCount, InitCommonControlsEx, LVCF_TEXT,
    LVCF_WIDTH, LVCOLUMNW, LVIF_IMAGE, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_DELETEITEM,
    LVM_ENSUREVISIBLE, LVM_GETITEMCOUNT, LVM_GETITEMW, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW,
    LVM_INSERTITEMW, LVM_SETBKCOLOR, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETIMAGELIST, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVM_SETITEMW, LVM_SETTEXTBKCOLOR,
    LVN_COLUMNCLICK, LVNI_SELECTED, LVSIL_SMALL, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, NMLISTVIEW,
    NMLVCUSTOMDRAW, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_GETITEMRECT, TCM_INSERTITEMW,
    TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_GETTOOLINFOW, TTM_SETMAXTIPWIDTH,
    TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW, UDM_SETBUDDY, UDM_SETRANGE32,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetFocus, VK_CONTROL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BM_GETIMAGE, BM_SETIMAGE, CallWindowProcW, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GWL_STYLE,
    GWLP_USERDATA, GWLP_WNDPROC, GetClassNameW, GetClientRect, GetCursorPos, GetMenuItemInfoW,
    GetParent, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    HMENU, HTCAPTION, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION, IsDialogMessageW,
    IsWindow, IsWindowVisible, KillTimer, LWA_ALPHA, LWA_COLORKEY, LoadCursorW, LoadIconW,
    MENUITEMINFOW, MF_GRAYED, MF_SEPARATOR, MF_STRING, MIIM_BITMAP, MSG, MessageBoxW,
    MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RegisterClassExW,
    STM_GETIMAGE, STM_SETIMAGE, SW_HIDE, SW_SHOW, SW_SHOWMINIMIZED, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetMenuItemInfoW, SetTimer, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_CTLCOLORBTN, WM_CTLCOLOREDIT,
    WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_MOUSEWHEEL,
    WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_NOTIFY, WM_QUIT, WM_SETFONT, WM_SETTEXT, WNDCLASSEXW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::form::{
    ControlSpec, Kind, Lang, MenuSpec, WindowSpec, listview_exstyle, native_exstyle, native_style,
};
use crate::list_order;
use crate::resources::Resources;
use crate::strong_rows;

/// `WM_CTLCOLOR*` background state. The foreground colour lives in
/// [`PaintInfo::fg`] and can be changed at runtime with
/// [`NativeForm::set_fg_color_var`]; brushes are kept alive for the process
/// lifetime (the original keeps its GUI resources alive until `GUIDelete`;
/// the Rust binary exits after the window closes).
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
    pub brush: isize,
    /// Owning top-level form HWND (cleaned when the form is destroyed).
    pub form: isize,
}

#[derive(Clone)]
struct PaintGlobals {
    /// Window background brush (`$COL_BACKCOLOR` 0xDACFA7): used by
    /// `WM_ERASEBKGND` and transparent labels.
    window_bg: isize,
    white: isize,
}

thread_local! {
    static PAINT: RefCell<HashMap<isize, PaintInfo>> = RefCell::new(HashMap::new());
    static PAINT_GLOBALS: RefCell<Option<PaintGlobals>> = const { RefCell::new(None) };
}

/// Controls that currently have a native tool registered on their form's
/// tooltip window: control hwnd -> (owner form hwnd, tooltip hwnd). Entries
/// are added by the spec tooltip pass and by [`NativeForm::ensure_tip`] /
/// [`NativeForm::update_tip`], and removed when the form is destroyed.
struct TipTool {
    form: isize,
    tooltip: isize,
}

thread_local! {
    static TIP_TOOLS: RefCell<HashMap<isize, TipTool>> = RefCell::new(HashMap::new());
}

/// Per-ListView row background colours (RGB `0x00RRGGBB`, converted to
/// `COLORREF` when painted). A ListView sends `NM_CUSTOMDRAW` to its parent
/// form via `WM_NOTIFY`, so the parent's window procedure answers it from
/// this map; each entry remembers its owning form and is dropped when the
/// ListView or the form is destroyed.
struct ListViewColorState {
    form: isize,
    rows: HashMap<usize, u32>,
}

/// Per-ListView small-image-list state for row icons: the `HIMAGELIST`
/// attached as `LVSIL_SMALL`, its square icon size and the cache of loaded
/// resource files (`lower-case file name -> image index`). Image lists are
/// created on demand by `listview_enable_icons`/`listview_enable_icon_images`
/// /`listview_set_item_icon`/`listview_add_item_icon_rgba` and destroyed when
/// the control or its owning form is destroyed. File-based and raw RGBA adds
/// (`listview_add_item_icon_rgba` / `listview_set_item_icon_rgba`) append to
/// the same `ImageList`, so their indices share one namespace.
struct ListViewIconState {
    form: isize,
    image_list: HIMAGELIST,
    size: u32,
    files: HashMap<String, i32>,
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
            | Self::Close { window }
            | Self::Destroyed { window }
            | Self::Wheel { window, .. }
            | Self::Key { window, .. } => *window,
        }
    }
}

thread_local! {
    static EVENTS: RefCell<Vec<UiEvent>> = const { RefCell::new(Vec::new()) };
    /// Live dynamically-set control bitmaps owned by `NativeForm`s on this
    /// thread plus runtime-created tracked bitmaps (`SCALEFILETOHBITMAP` /
    /// menu-item bitmaps), exposed by `inspect::dynamic_image_count`.
    static DYNAMIC_IMAGE_COUNT: Cell<usize> = const { Cell::new(0) };
    /// Amount inputs whose font follows the length of the number.
    static AMOUNT_INPUTS: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static AMOUNT_FONTS: RefCell<[isize; 3]> = const { RefCell::new([0; 3]) };
    /// The last created 1600x692 editor window.
    static EDITOR_WINDOW: Cell<isize> = const { Cell::new(0) };
    /// `$LBAPPTITLE` of the open editor, where `status` writes.
    static STATUS_LABEL: Cell<isize> = const { Cell::new(0) };
    /// Resources and language of the last created form, for `message_box`.
    static MESSAGE_CONTEXT: RefCell<Option<(Resources, Lang)>> = const { RefCell::new(None) };
    /// Runtime-created HBITMAP handles that are not owned by one control's
    /// `dynamic_bitmaps` map (`scale_file_to_hbitmap`, menu bitmaps). They are
    /// counted in `DYNAMIC_IMAGE_COUNT` until `delete_tracked_bitmap`.
    static TRACKED_BITMAPS: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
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
    EVENTS.with(|queue| std::mem::take(&mut *queue.borrow_mut()))
}

fn rgb_to_colorref(rgb: u32) -> COLORREF {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

fn colorref_to_rgb(color: COLORREF) -> u32 {
    ((color & 0xFF) << 16) | (color & 0xFF00) | ((color >> 16) & 0xFF)
}

/// `cbSize` accepted by the `tooltips_class32` control: the size of
/// `TTTOOLINFOW` up to (and excluding) the trailing `lpReserved` field that
/// the Windows SDK added for WinXP+. Passing `size_of::<TTTOOLINFOW>()`
/// (72 bytes on x64) makes `TTM_ADDTOOLW` / `TTM_GETTOOLINFOW` return FALSE.
fn toolinfo_size() -> u32 {
    std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32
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

// ---------------------------------------------------------------------------
// Window class + WndProc
// ---------------------------------------------------------------------------

const CLASS_NAME: &str = "ModToolNativeGui";
static REGISTER_CLASS: Once = Once::new();
static INIT_COMMON: Once = Once::new();

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

fn ensure_common_controls() {
    INIT_COMMON.call_once(|| unsafe {
        let init = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_WIN95_CLASSES | ICC_USEREX_CLASSES,
        };
        InitCommonControlsEx(&init);
    });
}

fn ensure_class_registered() {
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

fn paint_globals() -> PaintGlobals {
    PAINT_GLOBALS.with(|cell| {
        if let Some(existing) = cell.borrow().as_ref() {
            return existing.clone();
        }
        let bg = unsafe { CreateSolidBrush(rgb_to_colorref(0xDA_CF_A7)) as isize };
        let white = unsafe { CreateSolidBrush(rgb_to_colorref(0xFF_FF_FF)) as isize };
        let created = PaintGlobals {
            window_bg: bg,
            white,
        };
        *cell.borrow_mut() = Some(created.clone());
        created
    })
}

unsafe fn handle_ctlcolor(msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let hwnd = lparam as HWND;
    let hdc = wparam as HDC;
    let globals = paint_globals();
    let info = PAINT.with(|paint| paint.borrow().get(&(hwnd as isize)).copied());
    let Some(info) = info else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    if let Some(fg) = info.fg {
        unsafe { SetTextColor(hdc, fg) };
    }
    match msg {
        WM_CTLCOLORSTATIC => match info.bg {
            PaintBg::Solid(color) => {
                unsafe { SetBkColor(hdc, rgb_to_colorref(color)) };
                info.brush as LRESULT
            }
            PaintBg::Transparent | PaintBg::Default => {
                unsafe {
                    SetBkMode(hdc, 1 /* TRANSPARENT */)
                };
                if unsafe { paint_pictures_behind(hwnd, hdc) } {
                    return unsafe { GetStockObject(NULL_BRUSH) } as LRESULT;
                }
                globals.window_bg as LRESULT
            }
        },
        WM_CTLCOLORBTN => match info.bg {
            PaintBg::Solid(color) => {
                unsafe {
                    SetBkColor(hdc, rgb_to_colorref(color));
                    SetBkMode(hdc, 2 /* OPAQUE */);
                }
                info.brush as LRESULT
            }
            _ => {
                // AutoIt's default button face (Windows classic button).
                unsafe {
                    GetSysColorBrush(15 /* COLOR_BTNFACE */) as LRESULT
                }
            }
        },
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => match info.bg {
            PaintBg::Solid(color) => {
                unsafe { SetBkColor(hdc, rgb_to_colorref(color)) };
                info.brush as LRESULT
            }
            _ => {
                if info.kind == Kind::Edit || info.kind == Kind::Input {
                    // Coloured edit controls are painted by AutoIt's
                    // WM_CTLCOLOREDIT; without a colour they stay white.
                }
                globals.white as LRESULT
            }
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Draw the part of the form that lies behind a transparent label (window
/// colour plus the `Pic` controls created before it) into the label's DC, so
/// titles show the title bar picture instead of a box in the window colour.
/// Returns `false` when no picture is behind the control.
unsafe fn paint_pictures_behind(hwnd: HWND, hdc: HDC) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_CHILD, GW_HWNDNEXT, GetDlgCtrlID};
    unsafe {
        let parent = GetParent(hwnd);
        let own_id = GetDlgCtrlID(hwnd);
        let mut own: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut own);
        let mut pictures = Vec::new();
        // Earlier controls (title bar buttons) stay visible through the label.
        let mut covered = Vec::new();
        let mut sibling = GetWindow(parent, GW_CHILD);
        while !sibling.is_null() {
            let sibling_id = GetDlgCtrlID(sibling);
            let is_picture = PAINT.with(|paint| {
                paint
                    .borrow()
                    .get(&(sibling as isize))
                    .is_some_and(|info| info.kind == Kind::Pic)
            });
            if is_picture && IsWindowVisible(sibling) != 0 {
                let id = GetDlgCtrlID(sibling);
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(sibling, &mut rect);
                let overlaps = rect.left < own.right
                    && own.left < rect.right
                    && rect.top < own.bottom
                    && own.top < rect.bottom;
                let bitmap = SendMessageW(sibling, STM_GETIMAGE, 0, 0) as HBITMAP;
                if id < own_id && overlaps && !bitmap.is_null() {
                    pictures.push((id, rect, bitmap));
                }
            }
            if !is_picture && IsWindowVisible(sibling) != 0 && sibling_id < own_id {
                covered.push(sibling);
            }
            sibling = GetWindow(sibling, GW_HWNDNEXT);
        }
        if pictures.is_empty() {
            return false;
        }
        pictures.sort_by_key(|(id, ..)| *id);
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut client);
        let mut origin = POINT { x: 0, y: 0 };
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        for control in covered {
            let mut rect: RECT = std::mem::zeroed();
            GetWindowRect(control, &mut rect);
            windows_sys::Win32::Graphics::Gdi::ExcludeClipRect(
                hdc,
                rect.left - origin.x,
                rect.top - origin.y,
                rect.right - origin.x,
                rect.bottom - origin.y,
            );
        }
        FillRect(hdc, &client, paint_globals().window_bg as HBRUSH);
        let memory = CreateCompatibleDC(hdc);
        for (_, rect, bitmap) in pictures {
            let mut info: BITMAP = std::mem::zeroed();
            GetObjectW(
                bitmap as HGDIOBJ,
                std::mem::size_of::<BITMAP>() as i32,
                (&raw mut info).cast(),
            );
            let old = SelectObject(memory, bitmap as HGDIOBJ);
            BitBlt(
                hdc,
                rect.left - origin.x,
                rect.top - origin.y,
                info.bmWidth.min(rect.right - rect.left),
                info.bmHeight.abs().min(rect.bottom - rect.top),
                memory,
                0,
                0,
                SRCCOPY,
            );
            SelectObject(memory, old);
        }
        DeleteDC(memory);
    }
    true
}

/// Background erase for top-level windows created by this crate.
unsafe fn erase_background(hwnd: HWND, hdc: HDC) -> LRESULT {
    let _ = hwnd;
    let globals = paint_globals();
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(hwnd, &mut rect);
        FillRect(hdc, &rect, globals.window_bg as HBRUSH);
    }
    1
}

/// Answer a ListView `NM_CUSTOMDRAW` notification delivered to the parent
/// form's window procedure. Only controls with stored row colours take part:
/// `CDDS_PREPAINT` asks for item notifications (`CDRF_NOTIFYITEMDRAW`) and
/// `CDDS_ITEMPREPAINT` fills `clrTextBk` for coloured rows (`CDRF_NEWFONT`);
/// uncoloured rows and uncoloured ListViews return `CDRF_DODEFAULT` (0) and
/// draw exactly as before.
unsafe fn handle_listview_custom_draw(lparam: LPARAM) -> LRESULT {
    let draw = lparam as *mut NMLVCUSTOMDRAW;
    if draw.is_null() {
        return CDRF_DODEFAULT as LRESULT;
    }
    let draw = unsafe { &mut *draw };
    let key = draw.nmcd.hdr.hwndFrom as isize;
    let has_colors = LISTVIEW_COLORS.with(|colors| {
        colors
            .borrow()
            .get(&key)
            .is_some_and(|state| !state.rows.is_empty())
    });
    if !has_colors && !strong_rows::has(draw.nmcd.hdr.hwndFrom) {
        return CDRF_DODEFAULT as LRESULT;
    }
    match draw.nmcd.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
        CDDS_ITEMPREPAINT => {
            let row = list_order::row_at(draw.nmcd.hdr.hwndFrom, draw.nmcd.dwItemSpec);
            let rgb = LISTVIEW_COLORS.with(|colors| {
                colors
                    .borrow()
                    .get(&key)
                    .and_then(|state| state.rows.get(&row).copied())
            });
            if let Some(color) = rgb {
                draw.clrTextBk = rgb_to_colorref(color);
            }
            if strong_rows::prepare(draw) || rgb.is_some() {
                CDRF_NEWFONT as LRESULT
            } else {
                CDRF_DODEFAULT as LRESULT
            }
        }
        _ => CDRF_DODEFAULT as LRESULT,
    }
}

/// Border colour AutoIt draws around a push button that has a background
/// colour (`GUICtrlSetBkColor`).
const COLOR_BUTTON_BORDER: u32 = 0x00_3C_74;

/// Paint a push button with an explicit background colour the way AutoIt does:
/// a rounded dark blue frame filled with the colour. Bitmap buttons and
/// buttons without a colour keep the themed drawing (`None`).
unsafe fn handle_button_custom_draw(lparam: LPARAM) -> Option<LRESULT> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreatePen, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DrawFocusRect, DrawTextW, PS_SOLID,
        RoundRect,
    };
    use windows_sys::Win32::UI::Controls::{
        CDDS_PREERASE, CDIS_DISABLED, CDIS_FOCUS, CDIS_SELECTED, CDRF_SKIPDEFAULT,
    };
    let draw = unsafe { &*(lparam as *const NMCUSTOMDRAW) };
    let hwnd = draw.hdr.hwndFrom;
    let info = PAINT.with(|paint| paint.borrow().get(&(hwnd as isize)).copied())?;
    let PaintBg::Solid(color) = info.bg else {
        return None;
    };
    if info.kind != Kind::Button || unsafe { SendMessageW(hwnd, BM_GETIMAGE, 0, 0) } != 0 {
        return None;
    }
    if draw.dwDrawStage != CDDS_PREERASE && draw.dwDrawStage != CDDS_PREPAINT {
        return Some(CDRF_DODEFAULT as LRESULT);
    }
    let hdc = draw.hdc;
    let mut rect = draw.rc;
    unsafe {
        FillRect(hdc, &rect, paint_globals().window_bg as HBRUSH);
        let pen = CreatePen(PS_SOLID, 1, rgb_to_colorref(COLOR_BUTTON_BORDER));
        let brush = CreateSolidBrush(rgb_to_colorref(color));
        let old_pen = SelectObject(hdc, pen as HGDIOBJ);
        let old_brush = SelectObject(hdc, brush as HGDIOBJ);
        RoundRect(
            hdc,
            rect.left + 1,
            rect.top + 1,
            rect.right - 1,
            rect.bottom - 1,
            6,
            6,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);

        let length = GetWindowTextLengthW(hwnd);
        let mut text = vec![0u16; length as usize + 1];
        let length = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
        let font = SendMessageW(hwnd, 0x0031 /* WM_GETFONT */, 0, 0) as HGDIOBJ;
        let old_font = SelectObject(hdc, font);
        SetBkMode(hdc, 1 /* TRANSPARENT */);
        let disabled = draw.uItemState & CDIS_DISABLED != 0;
        SetTextColor(
            hdc,
            if disabled {
                windows_sys::Win32::Graphics::Gdi::GetSysColor(17 /* COLOR_GRAYTEXT */)
            } else {
                info.fg.unwrap_or(0)
            },
        );
        if draw.uItemState & CDIS_SELECTED != 0 {
            rect.left += 1;
            rect.top += 1;
            rect.right += 1;
            rect.bottom += 1;
        }
        DrawTextW(
            hdc,
            text.as_ptr(),
            length,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(hdc, old_font);
        if draw.uItemState & CDIS_FOCUS != 0 {
            let mut focus = draw.rc;
            focus.left += 3;
            focus.top += 3;
            focus.right -= 3;
            focus.bottom -= 3;
            DrawFocusRect(hdc, &focus);
        }
    }
    Some(CDRF_SKIPDEFAULT as LRESULT)
}

unsafe extern "system" fn wnd_proc(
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
                    push_event(UiEvent::Command {
                        window: hwnd as isize,
                        id,
                        code,
                    });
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
            WM_ERASEBKGND => erase_background(hwnd, wparam as HDC),
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                handle_ctlcolor(msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

// ---------------------------------------------------------------------------
// Drag subclass for `$GUI_WS_EX_PARENTDRAG` pictures (AutoIt's top bar/frame)
// ---------------------------------------------------------------------------

thread_local! {
    static DRAG_PROCS: RefCell<HashMap<isize, isize>> = RefCell::new(HashMap::new());
}

unsafe extern "system" fn drag_proc(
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

// ---------------------------------------------------------------------------
// ListView subclass (row-colour cleanup on WM_NCDESTROY)
// ---------------------------------------------------------------------------
//
// Row colours are painted through the parent form's `WM_NOTIFY` /
// `NM_CUSTOMDRAW` handler (`handle_listview_custom_draw`) because a ListView
// sends its notifications to its parent, not to itself. Each `SysListView32`
// created by `NativeForm` is still subclassed with this forwarding proc so
// its per-control colour state (and original proc) is released when the
// control is destroyed individually.

unsafe extern "system" fn listview_proc(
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

// ---------------------------------------------------------------------------
// Bitmaps (decoded with the pure-Rust `image` crate, uploaded to GDI DIB)
// ---------------------------------------------------------------------------

/// Build a 32-bit top-down BGRA DIB section from an RGBA image.
///
/// `background = Some(rgb)` flattens straight alpha onto that colour
/// (`out = (src * a + rgb * (255 - a) + 127) / 255`, result alpha 255), which
/// matches the opaque GDI/GDI+ control backdrop blend. `None` keeps the raw
/// RGBA channels (straight alpha) unchanged, like [`load_hbitmap`].
/// Dimensions `0` or `> 8192` are rejected (`None`).
fn rgba_to_hbitmap(image: &image::RgbaImage, background: Option<[u8; 3]>) -> Option<HBITMAP> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for (index, pixel) in image.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            let (r, g, b, a) = match background {
                Some(bg) => {
                    let alpha = u32::from(a);
                    let inverse = 255 - alpha;
                    let blend = |source: u8, backdrop: u8| -> u8 {
                        ((u32::from(source) * alpha + u32::from(backdrop) * inverse + 127) / 255)
                            .min(255) as u8
                    };
                    (blend(r, bg[0]), blend(g, bg[1]), blend(b, bg[2]), 255)
                }
                None => (r, g, b, a),
            };
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        Some(bitmap)
    }
}

/// Load any BMP/JPEG/PNG as a 32-bit top-down DIB section for a STATIC
/// `SS_BITMAP` or BUTTON `BS_BITMAP`.
/// Image of a picture control. The original shows the button-face grey of
/// these images (only `back_chain*.bmp` has it) in the window colour.
fn load_picture(path: &Path) -> Option<HBITMAP> {
    let mut image = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .to_rgba8();
    for pixel in image.pixels_mut() {
        if pixel.0[..3] == [240, 240, 240] {
            pixel.0 = [0xDA, 0xCF, 0xA7, 255];
        }
    }
    rgba_to_hbitmap(&image, None)
}

fn load_hbitmap(path: &Path) -> Option<HBITMAP> {
    let decoded = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .to_rgba8();
    rgba_to_hbitmap(&decoded, None)
}

/// Resize `image` to `width × height` with the runtime's Triangle filter
/// (`_GDIPLUS_IMAGERESIZE` replacement shared by `icon_rgba_hbitmap` and
/// `SCALEFILETOHBITMAP`). Exact-size images are cloned unchanged.
fn resize_rgba(image: &image::RgbaImage, width: u32, height: u32) -> image::RgbaImage {
    if image.width() == width && image.height() == height {
        image.clone()
    } else {
        image::imageops::resize(image, width, height, image::imageops::FilterType::Triangle)
    }
}

/// Scale an RGBA image to `size × size` and build a 32-bit top-down DIB
/// section (BGRA, straight alpha) for `ImageList_Add`.
fn icon_rgba_hbitmap(image: &image::RgbaImage, size: i32) -> Option<HBITMAP> {
    if size <= 0 {
        return None;
    }
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    let scaled = resize_rgba(image, size as u32, size as u32);
    rgba_to_hbitmap(&scaled, None)
}

/// Maximum dimension accepted by [`scale_file_to_hbitmap`] and the other
/// bitmap builders (matches `rgba_to_hbitmap`).
pub const MAX_BITMAP_DIMENSION: i32 = 8192;

/// Register a runtime-created HBITMAP in the thread-local tracked-bitmap set
/// (counted in `inspect::dynamic_image_count` until [`delete_tracked_bitmap`]).
fn register_tracked_bitmap(handle: HBITMAP) -> HBITMAP {
    if !handle.is_null() {
        let inserted = TRACKED_BITMAPS.with(|set| set.borrow_mut().insert(handle as isize));
        if inserted {
            DYNAMIC_IMAGE_COUNT.with(|count| count.set(count.get() + 1));
        }
    }
    handle
}

/// Free a runtime-created HBITMAP (e.g. from [`scale_file_to_hbitmap`] or a
/// menu bitmap pair). Removes it from dynamic-image tracking and calls
/// `DeleteObject`; returns whether `DeleteObject` succeeded. Passing a handle
/// that is not tracked (e.g. a static spec bitmap) still deletes it but does
/// not change `inspect::dynamic_image_count`, so callers must only pass
/// handles they own.
pub fn delete_tracked_bitmap(handle: HBITMAP) -> bool {
    if handle.is_null() {
        return false;
    }
    let tracked = TRACKED_BITMAPS.with(|set| set.borrow_mut().remove(&(handle as isize)));
    let deleted = unsafe { DeleteObject(handle) != 0 };
    if tracked {
        DYNAMIC_IMAGE_COUNT.with(|count| count.set(count.get().saturating_sub(1)));
    }
    deleted
}

/// `SCALEFILETOHBITMAP($FNAME, $X = 16, $Y = 16)` (AutoIt 43330–43344):
///
/// * `_GDIPLUS_IMAGELOADFROMFILE($FNAME)` → decode BMP/PNG/JPEG through the
///   `image` crate and DDS through [`crate::icon_ui::decode_image`];
/// * `_GDIPLUS_IMAGERESIZE($HIMAGE, $X, $Y)` → [`resize_rgba`] (the runtime's
///   shared Triangle filter; the AutoIt wrapper defaults to
///   `HighQualityBicubic` at line 13153, exact-size images are not resampled);
/// * `_GDIPLUS_BITMAPCREATEHBITMAPFROMBITMAP($SCALED)` → 32bpp top-down DIB
///   (`rgba_to_hbitmap`, straight alpha, like `set_image_path`).
///
/// Returns `None` when the file cannot be read/decoded or the dimensions are
/// outside `1..=8192`. The returned `HBITMAP` is **tracked** in the runtime's
/// dynamic-image accounting (`inspect::dynamic_image_count`,
/// `inspect::is_tracked_bitmap`): free it with [`delete_tracked_bitmap`], or
/// pass it to [`NativeForm::show_menu_var_with_bitmaps`] /
/// [`NativeForm::show_menu_at_with_bitmaps`], which clean it up after the
/// menu closes.
pub fn scale_file_to_hbitmap(path: &Path, width: i32, height: i32) -> Option<HBITMAP> {
    if !(1..=MAX_BITMAP_DIMENSION).contains(&width) || !(1..=MAX_BITMAP_DIMENSION).contains(&height)
    {
        return None;
    }
    let decoded = crate::icon_ui::decode_image(path).ok()?;
    let scaled = resize_rgba(&decoded, width as u32, height as u32);
    let bitmap = rgba_to_hbitmap(&scaled, None)?;
    Some(register_tracked_bitmap(bitmap))
}

/// Read a 32bpp top-down `DIBSECTION` header from a runtime-created HBITMAP.
fn dib_section(handle: HBITMAP) -> Option<DIBSECTION> {
    if handle.is_null() {
        return None;
    }
    let mut section: DIBSECTION = unsafe { std::mem::zeroed() };
    let got = unsafe {
        GetObjectW(
            handle as HGDIOBJ,
            std::mem::size_of::<DIBSECTION>() as i32,
            &mut section as *mut DIBSECTION as *mut c_void,
        )
    };
    if got < std::mem::size_of::<DIBSECTION>() as i32
        || section.dsBm.bmBits.is_null()
        || section.dsBmih.biBitCount != 32
    {
        return None;
    }
    Some(section)
}

/// Read one `[r, g, b, a]` pixel from a 32bpp top-down DIB HBITMAP created by
/// this runtime (`rgba_to_hbitmap` / `scale_file_to_hbitmap`).
fn dib_pixel(handle: HBITMAP, x: u32, y: u32) -> Option<[u8; 4]> {
    let section = dib_section(handle)?;
    let width = section.dsBmih.biWidth;
    let height = section.dsBmih.biHeight.abs();
    if width <= 0 || height == 0 || x >= width as u32 || y >= height as u32 {
        return None;
    }
    // Every HBITMAP created by this runtime is a 32bpp top-down DIB: memory
    // row 0 is image row 0.
    let offset = ((y * width as u32 + x) * 4) as usize;
    let bytes = unsafe { (section.dsBm.bmBits as *const u8).add(offset) };
    let (b, g, r, a) = unsafe { (*bytes, *bytes.add(1), *bytes.add(2), *bytes.add(3)) };
    Some([r, g, b, a])
}

fn dib_dimensions(handle: HBITMAP) -> Option<(i32, i32)> {
    let section = dib_section(handle)?;
    let width = section.dsBmih.biWidth;
    let height = section.dsBmih.biHeight.abs();
    (width > 0 && height > 0).then_some((width, height))
}

/// Decode a BMP/PNG/JPEG with the `image` crate, scale it to `size × size`
/// and build a 32-bit top-down DIB section (BGRA, straight alpha) for
/// `ImageList_Add`.
fn load_icon_hbitmap(path: &Path, size: i32) -> Option<HBITMAP> {
    if size <= 0 {
        return None;
    }
    let decoded = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .to_rgba8();
    icon_rgba_hbitmap(&decoded, size)
}

/// Add one RGBA image (scaled to `size × size`, 32bpp BGRA with straight
/// alpha) to an existing `HIMAGELIST` and return its new image index. The
/// temporary DIB is deleted after `ImageList_Add` (which copies the pixels).
fn image_list_add_rgba(image_list: HIMAGELIST, image: &image::RgbaImage, size: u32) -> Option<i32> {
    if image_list == 0 {
        return None;
    }
    let bitmap = icon_rgba_hbitmap(image, i32::try_from(size).ok()?)?;
    let index = unsafe { ImageList_Add(image_list, bitmap, std::ptr::null_mut()) };
    unsafe {
        let _ = DeleteObject(bitmap);
    }
    (index >= 0).then_some(index)
}

/// Set (or clear with `image < 0`) the `iImage` of one ListView row via
/// `LVM_SETITEMW` (`LVIF_IMAGE` only; text/state untouched).
fn set_listview_item_image(hwnd: HWND, row: usize, image: i32) -> bool {
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.mask = LVIF_IMAGE;
    item.iItem = row as i32;
    item.iSubItem = 0;
    item.iImage = image;
    unsafe { SendMessageW(hwnd, LVM_SETITEMW, 0, &item as *const LVITEMW as isize) != 0 }
}

/// Whether one ListView currently has a small image list created by this
/// runtime (`LVSIL_SMALL`).
fn listview_has_icon_list(hwnd: HWND) -> bool {
    LISTVIEW_ICONS.with(|icons| {
        icons
            .borrow()
            .get(&(hwnd as isize))
            .is_some_and(|state| state.image_list != 0)
    })
}

/// Destroy one ListView icon state (detaching `LVSIL_SMALL` first when the
/// control is still alive).
unsafe fn destroy_listview_icon_state(hwnd: HWND, state: Option<ListViewIconState>, detach: bool) {
    if let Some(state) = state {
        if state.image_list != 0 {
            unsafe {
                if detach && !hwnd.is_null() && IsWindow(hwnd) != 0 {
                    SendMessageW(hwnd, LVM_SETIMAGELIST, LVSIL_SMALL as usize, 0);
                }
                ImageList_Destroy(state.image_list);
            }
        }
    }
}

/// Remove and destroy the small image list of one ListView control.
fn drop_listview_icon_list(hwnd: HWND, detach: bool) {
    let state = LISTVIEW_ICONS.with(|icons| icons.borrow_mut().remove(&(hwnd as isize)));
    unsafe {
        destroy_listview_icon_state(hwnd, state, detach);
    }
}

/// Drop all ListView icon image lists owned by one form (called from the
/// parent form's `WM_DESTROY`; each ListView subclass cleans up its own entry
/// on `WM_NCDESTROY` when a control is destroyed individually).
fn clear_listview_icons_for_form(form: isize) {
    let removed: Vec<(isize, ListViewIconState)> = LISTVIEW_ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        let keys: Vec<isize> = icons
            .iter()
            .filter(|(_, state)| state.form == form)
            .map(|(key, _)| *key)
            .collect();
        keys.into_iter()
            .filter_map(|key| icons.remove(&key).map(|state| (key, state)))
            .collect()
    });
    for (key, state) in removed {
        unsafe {
            destroy_listview_icon_state(key as HWND, Some(state), true);
        }
    }
}

// ---------------------------------------------------------------------------
// Native form
// ---------------------------------------------------------------------------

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

/// Options for creating a form window.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateOptions {
    /// Explicit screen position; `None` centres on the primary monitor.
    pub position: Option<(i32, i32)>,
    /// Owner/parent window (QuickLoad is owned by the Product editor).
    pub owner: Option<HWND>,
    /// `$G_MANUAL_GUID` (`Global $G_MANUAL_GUID = 0`, line 38399).
    pub manual_guid: bool,
    /// Do not show the window immediately (the caller shows it after binding).
    pub hidden: bool,
    /// Initial text override for specific spec instances (e.g. `$LBAPPTITLE`).
    pub initial_text: &'static [(&'static str, &'static str)],
    /// Source position offset relative to the owner (QuickLoad: +410,+26).
    pub owner_offset: Option<(i32, i32)>,
}

/// Tab-control bookkeeping: the control index of the `SysTabControl32` and the
/// control indices that belong to each page (in `GUICtrlCreateTabItem` order).
#[derive(Debug, Clone, Default)]
struct TabState {
    tab_index: usize,
    pages: Vec<Vec<usize>>,
}

/// AutoIt tab semantics (GUICtrlCreateTabItem docs): controls created after a
/// non-empty tab item belong to that page until the next tab item; an empty
/// tab item closes the tab structure. Tab items are not windows.
fn compute_tab_layout(
    specs: &[ControlSpec],
    lang: Lang,
) -> (Vec<TabState>, Vec<Option<(usize, usize)>>) {
    let mut tabs: Vec<TabState> = Vec::new();
    let mut control_page: Vec<Option<(usize, usize)>> = vec![None; specs.len()];
    let mut current_tab: Option<usize> = None;
    let mut current_page: Option<usize> = None;
    for (index, spec) in specs.iter().enumerate() {
        match spec.kind {
            Kind::Tab => {
                tabs.push(TabState {
                    tab_index: index,
                    pages: Vec::new(),
                });
                current_tab = Some(tabs.len() - 1);
                current_page = None;
            }
            Kind::TabItem => {
                if let Some(tab) = current_tab {
                    if spec.text(lang).is_empty() {
                        control_page[index] = Some((tab, usize::MAX));
                        current_page = None;
                    } else {
                        tabs[tab].pages.push(Vec::new());
                        current_page = Some(tabs[tab].pages.len() - 1);
                        control_page[index] = Some((tab, tabs[tab].pages.len() - 1));
                    }
                }
            }
            _ => {
                if let (Some(tab), Some(page)) = (current_tab, current_page) {
                    tabs[tab].pages[page].push(index);
                    control_page[index] = Some((tab, page));
                }
            }
        }
    }
    (tabs, control_page)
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
    /// HBITMAPs created at runtime by [`Self::set_image`],
    /// [`Self::set_image_path`], [`Self::set_image_rgba`] /
    /// [`Self::set_image_rgba_on`], keyed by control HWND. Replaced entries
    /// and all remaining entries are `DeleteObject`-ed on replacement /
    /// `NativeForm` drop; static spec bitmaps loaded by `load_image_cached`
    /// are never tracked and therefore never double-freed.
    dynamic_bitmaps: RefCell<HashMap<isize, HBITMAP>>,
}

impl NativeForm {
    /// Create the top-level window and every active control in AutoIt creation
    /// order. `owned` forms are centred relative to their owner like
    /// `QUICKLOAD` (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2`).
    pub fn create(
        window: &WindowSpec,
        specs: &'static [ControlSpec],
        menus: &'static [MenuSpec],
        resources: &Resources,
        lang: Lang,
        options: CreateOptions,
    ) -> Result<Self, String> {
        ensure_common_controls();
        ensure_class_registered();
        // The original only names "Bookman Old Style"; it never loads the TTF in
        // `res`, so GDI picks the installed font or its own substitute.
        let _ = paint_globals();
        let hinstance = hinstance();
        let class_name = class_name_wide(CLASS_NAME);
        let title = wide(window.title);

        let (x, y) = if let Some(position) = options.position {
            position
        } else if let (Some(owner), Some((dx, dy))) = (options.owner, options.owner_offset) {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetWindowRect(owner, &mut rect) };
            (rect.left + dx, rect.top + dy)
        } else {
            let sw = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(0) };
            let sh = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(1) };
            ((sw - window.width) / 2, (sh - window.height) / 2)
        };

        let hwnd = unsafe {
            CreateWindowExW(
                window.exstyle,
                class_name.as_ptr(),
                title.as_ptr(),
                window.style & !WS_VISIBLE,
                x,
                y,
                window.width,
                window.height,
                options.owner.unwrap_or(std::ptr::null_mut()),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW failed for the top-level form window".to_owned());
        }
        let editor = (window.width, window.height) == (1600, 692);
        if editor {
            EDITOR_WINDOW.with(|cell| cell.set(hwnd as isize));
        }
        MESSAGE_CONTEXT.with(|context| {
            let mut context = context.borrow_mut();
            if editor || context.is_none() {
                *context = Some((resources.clone(), lang));
            }
        });
        // Main forms: `_WinAPI_SetLayeredWindowAttributes($GUI, 16711935)` ->
        // magenta colour key. `$FACTORYEXGUI` is created with WS_EX_LAYERED but
        // the source never sets attributes; Windows will not show a layered
        // window without them, so use a full alpha (fixed defect).
        if window.color_key != 0 {
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, window.color_key, 0, LWA_COLORKEY);
            }
        } else if (window.exstyle & 0x0008_0000) != 0 {
            unsafe {
                let _ = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }
        }

        let (tabs, control_page) = compute_tab_layout(specs, lang);
        let mut form = NativeForm {
            hwnd,
            specs,
            menus,
            lang,
            controls: Vec::with_capacity(specs.len()),
            menu_handles: Vec::new(),
            menu_items: HashMap::new(),
            tabs,
            control_page,
            tooltip: std::ptr::null_mut(),
            hinstance,
            background: window.background,
            dynamic_bitmaps: RefCell::new(HashMap::new()),
        };

        // Virtual "form" font: GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT).
        let mut fonts: Vec<(u32, u16, String, HFONT)> = Vec::new();
        let mut bitmaps: HashMap<String, Option<HBITMAP>> = HashMap::new();

        for (index, spec) in specs.iter().enumerate() {
            if !spec.active(options.manual_guid) {
                form.controls.push(None);
                continue;
            }
            match spec.kind {
                Kind::TabItem => {
                    // GUICtrlCreateTabItem: insert the page label into the
                    // active tab control. An empty label closes the structure
                    // and inserts nothing.
                    if let Some((tab, page)) = form.control_page[index]
                        && page != usize::MAX
                        && let Some(tab_hwnd) = form
                            .controls
                            .get(form.tabs[tab].tab_index)
                            .copied()
                            .flatten()
                    {
                        let label = spec.text(lang);
                        if !label.is_empty() {
                            let mut buffer = wide(label);
                            let mut item: TCITEMW = unsafe { std::mem::zeroed() };
                            item.mask = TCIF_TEXT;
                            item.pszText = buffer.as_mut_ptr();
                            item.cchTextMax = buffer.len() as i32;
                            unsafe {
                                SendMessageW(
                                    tab_hwnd,
                                    TCM_INSERTITEMW,
                                    page,
                                    &item as *const TCITEMW as isize,
                                );
                            }
                        }
                    }
                    form.controls.push(None);
                    continue;
                }
                Kind::Dummy => {
                    form.controls.push(None);
                    continue;
                }
                _ => {}
            }
            let hidden_page = form.control_page[index].is_some_and(|(_, page)| page > 0);
            let control = form.create_control(
                spec,
                index,
                resources,
                lang,
                &mut fonts,
                &mut bitmaps,
                options,
                hidden_page,
            )?;
            form.controls.push(Some(control));
            form.install_paint(spec, control);
        }

        // `_GUICtrlTab_SetBkColor`: the background label is positioned from the
        // tab control's display rectangle (TCM_GETITEMRECT with index -1) after
        // all tab items have been inserted, then placed below the tab header.
        form.place_tab_background_labels();

        // UpDown buddy association (`GUICtrlCreateUpdown($IEXPBASEMORALE)`).
        for (index, spec) in specs.iter().enumerate() {
            if spec.kind != Kind::Updown {
                continue;
            }
            let Some(updown) = form.controls[index] else {
                continue;
            };
            let buddy = specs
                .iter()
                .enumerate()
                .find(|(_, other)| other.var == spec.parent && other.kind == Kind::Input)
                .and_then(|(other_index, _)| form.controls[other_index]);
            if let Some(buddy) = buddy {
                unsafe {
                    SendMessageW(updown, UDM_SETBUDDY, buddy as usize, 0);
                    // AutoIt's default range, read from the running original.
                    SendMessageW(updown, UDM_SETRANGE32, -32767i32 as usize, 32767);
                }
            }
        }

        // ListView columns, extended style and colours.
        for (index, spec) in specs.iter().enumerate() {
            let Some(control) = form.controls[index] else {
                continue;
            };
            if spec.kind == Kind::ListView {
                form.setup_listview(spec, control);
            }
        }

        // Native tooltip control (AutoIt's GUICtrlSetTip target).
        form.install_tooltips(resources, lang);

        // Native HMENU popup menus (GUICtrlCreateContextMenu/MenuItem).
        form.install_menus(menus, lang);

        if !options.hidden {
            if offscreen_ui_enabled() {
                show_offscreen(hwnd);
            } else {
                unsafe {
                    ShowWindow(hwnd, SW_SHOW);
                    UpdateWindow(hwnd);
                }
            }
        }
        if let Some(label) = form.hwnd_by_var("$LBAPPTITLE") {
            STATUS_LABEL.with(|cell| cell.set(label as isize));
        }
        Ok(form)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_control(
        &self,
        spec: &ControlSpec,
        index: usize,
        resources: &Resources,
        lang: Lang,
        fonts: &mut Vec<(u32, u16, String, HFONT)>,
        bitmaps: &mut HashMap<String, Option<HBITMAP>>,
        options: CreateOptions,
        hidden_inactive_page: bool,
    ) -> Result<HWND, String> {
        // AutoIt hides controls of non-selected tab pages at creation time.
        let mut effective = *spec;
        if hidden_inactive_page {
            effective.visible = false;
        }
        let class = class_name_wide(spec.kind.class_name());
        let text = if spec.kind == Kind::ListView {
            String::new()
        } else {
            spec.text(lang).to_owned()
        };
        let text_wide = wide(&text);
        let id = CONTROL_ID_BASE + index as u32;
        let style = native_style(&effective);
        let exstyle = native_exstyle(spec);
        let control = unsafe {
            CreateWindowExW(
                exstyle,
                class.as_ptr(),
                text_wide.as_ptr(),
                style,
                spec.rect.x,
                spec.rect.y,
                spec.rect.w,
                spec.rect.h,
                self.hwnd,
                id as usize as HMENU,
                self.hinstance,
                std::ptr::null(),
            )
        };
        if control.is_null() {
            return Err(format!(
                "CreateWindowExW failed for {} ({}, line {})",
                spec.instance,
                spec.kind.class_name(),
                spec.line
            ));
        }
        // Store the control index as user data for WM_CTLCOLOR/notification lookup.
        unsafe {
            SetWindowLongPtrW(control, GWLP_USERDATA, index as isize);
        }
        let font = self.font_for(spec, fonts);
        unsafe {
            SendMessageW(control, WM_SETFONT, font as usize, 1);
        }
        // Declarative initial check state (`ControlSpec::checked`, e.g. F52's
        // `$CBBONUSMODS`, `$CBCRAFT[*]`, `$BTCLOSERESEARCH`). Apps still
        // override it from their models during initialisation.
        if spec.checked && matches!(spec.kind, Kind::Checkbox | Kind::Radio) {
            unsafe {
                SendMessageW(
                    control, 0x00F1, /* BM_SETCHECK */
                    1,      /* BST_CHECKED */
                    0,
                );
            }
        }
        // Static/Pic bitmap.
        if spec.kind == Kind::Pic {
            let image = spec.image_for(lang);
            if !image.is_empty() {
                let name = format!("{image}|picture");
                let loaded = *bitmaps.entry(name).or_insert_with(|| {
                    resources
                        .res_file(image)
                        .and_then(|path| load_picture(&path))
                });
                if let Some(bitmap) = loaded {
                    let bitmap = match unsafe { stretched_copy(control, bitmap) } {
                        Some(copy) => {
                            let name = format!("{image}|{}", control as isize);
                            bitmaps.insert(name, Some(copy));
                            copy
                        }
                        None => bitmap,
                    };
                    unsafe {
                        SendMessageW(
                            control,
                            STM_SETIMAGE,
                            0, /* IMAGE_BITMAP */
                            bitmap as isize,
                        );
                    }
                }
            }
        }
        if spec.kind == Kind::Button {
            let image = spec.image_for(lang);
            if !image.is_empty() && (native_style(&effective) & 0x80) != 0 {
                if let Some(bitmap) = load_image_cached(bitmaps, resources, image) {
                    unsafe {
                        SendMessageW(control, BM_SETIMAGE, 0, bitmap as isize);
                    }
                }
            }
        }
        // Drag-handle pictures ($GUI_WS_EX_PARENTDRAG 0x100000).
        // Fixed defect: `form::is_drag_handle` tests the raw `exstyle_value as
        // u32`, so the default sentinel `-1` (0xFFFF_FFFF) matched every Pic
        // and subclassed all of them as drag handles (clicking any picture
        // dragged the form and leaked `DRAG_PROCS` entries). Only an explicit
        // non-negative exstyle with the drag bit is a drag handle.
        let drag_handle = spec.kind == Kind::Pic
            && spec.exstyle_value >= 0
            && (spec.exstyle_value as u32 & 0x10_0000) != 0;
        if drag_handle {
            unsafe {
                let old = SetWindowLongPtrW(control, GWLP_WNDPROC, drag_proc as *const () as isize);
                DRAG_PROCS.with(|procs| {
                    procs.borrow_mut().insert(control as isize, old);
                });
            }
        }
        let _ = options;
        Ok(control)
    }

    fn font_for(&self, spec: &ControlSpec, fonts: &mut Vec<(u32, u16, String, HFONT)>) -> HFONT {
        let key_pt = (spec.font.pt * 10.0).round() as u32;
        let face = spec.font.face.to_owned();
        if let Some((_, _, _, font)) = fonts.iter().find(|(pt, weight, font_face, _)| {
            *pt == key_pt && *weight == spec.font.weight && *font_face == face
        }) {
            return *font;
        }
        let font = unsafe { create_font(spec.font.pt, spec.font.weight.into(), &face) };
        fonts.push((key_pt, spec.font.weight, face, font));
        font
    }

    fn install_paint(&self, spec: &ControlSpec, control: HWND) {
        if spec.kind == Kind::ListView && spec.fg >= 0 {
            // LVM_SETTEXTCOLOR
            let color = rgb_to_colorref(spec.fg as u32);
            unsafe { SendMessageW(control, 0x1024, 0, color as isize) };
        }
        let fg = if spec.fg >= 0 {
            Some(rgb_to_colorref(spec.fg as u32))
        } else {
            None
        };
        let bg = match spec.bg {
            -2 => PaintBg::Transparent,
            -3 => {
                // Label/checkbox/radio and default buttons: transparent/classic face.
                if matches!(spec.kind, Kind::Label | Kind::Checkbox | Kind::Radio) {
                    PaintBg::Transparent
                } else {
                    PaintBg::Default
                }
            }
            value if value >= 0 => PaintBg::Solid(value as u32),
            _ => PaintBg::Default,
        };
        let brush = match bg {
            PaintBg::Solid(color) => unsafe { CreateSolidBrush(rgb_to_colorref(color)) as isize },
            _ => 0,
        };
        PAINT.with(|paint| {
            paint.borrow_mut().insert(
                control as isize,
                PaintInfo {
                    kind: spec.kind,
                    fg,
                    bg,
                    brush,
                    form: self.hwnd as isize,
                },
            );
        });
    }

    fn setup_listview(&self, spec: &ControlSpec, control: HWND) {
        unsafe {
            let ext = listview_exstyle(spec);
            SendMessageW(control, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, ext as isize);
            // Columns from the '|'-separated AutoIt text argument.
            for (column, label) in spec.text(self.lang).split('|').enumerate() {
                let mut text = wide(label);
                let mut item: LVCOLUMNW = std::mem::zeroed();
                item.mask = LVCF_TEXT | LVCF_WIDTH;
                item.cx = -2; // LVSCW_AUTOSIZE_USEHEADER
                item.pszText = text.as_mut_ptr();
                SendMessageW(
                    control,
                    LVM_INSERTCOLUMNW,
                    column,
                    &item as *const LVCOLUMNW as isize,
                );
            }
            // Column widths set after creation by the original editor:
            //   CREATEPRODUCTGUI 57720:     $LPRODUCTLISTS  col 0 = 320
            //   FARM_EDITOR 71808 / FACTORY7_EDITOR 72309:
            //                                $LTARGETLIST    col 0 = 290
            //   BUILDMENUCOLUMNCORRECT 62948-62954:
            //                                $LBUILDMENULIST  = 120,62,132,84,70,0,80
            let widths: &[i32] = match spec.var {
                // CREATEITEMGUI 61938-62133, 62587-62598.
                "$LREPLACE" => &[138, 138, 60, 60],
                "$LGUILDHOUSEACTIONS" => &[148, 48, 48],
                "$LCRAFTITEMS" => &[144, 56],
                "$LPASSIVELIST" => &[120, 80],
                "$LRESIDENTBONUS" => &[160, 48, 48],
                "$LNEEDBONUS" => &[230, 80, 100],
                "$LTARGETLIST" if spec.function == "CREATEITEMGUI" => &[262],
                "$LORIGINSLIST" => &[262],
                "$LSKINS" => &[180],              // 61786
                "$LTRADERLIST" => &[300, 84, 84], // 69035-69037
                "$LTRIGGERLIST" => &[260, 84],    // 69043-69044
                "$CONNECTS" => &[150, 0, 150, 0], // 76735-76738
                "$LNEWMENUS" => &[200, 100],      // 75781, 76246
                "$LPRODUCTLISTS" => &[320, 50, 44],
                "$LTARGETLIST" => &[290, 50],
                "$LBUILDMENULIST" => &[120, 62, 132, 84, 70, 0, 80],
                _ => &[],
            };
            for (column, width) in widths.iter().enumerate() {
                SendMessageW(control, LVM_SETCOLUMNWIDTH, column, *width as isize);
            }
            if spec.bg >= 0 {
                let color = rgb_to_colorref(spec.bg as u32);
                SendMessageW(control, LVM_SETBKCOLOR, 0, color as isize);
                SendMessageW(control, LVM_SETTEXTBKCOLOR, 0, color as isize);
            }
            if spec.var == "$PRODPOP_LRESIDENTSLIST" {
                SendMessageW(
                    control,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    0,
                    0x20, /* FULLROWSELECT */
                );
            }
            // Subclass for row-colour state cleanup on WM_NCDESTROY; all
            // messages are forwarded unchanged to the original ListView proc.
            let old = SetWindowLongPtrW(control, GWLP_WNDPROC, listview_proc as *const () as isize);
            LISTVIEW_PROCS.with(|procs| {
                procs.borrow_mut().insert(control as isize, old);
            });
            list_order::register(control, spec.var);
        }
    }

    /// Position the `_GUICtrlTab_SetBkColor` background label. The original
    /// computes it as `$ATABPOS + 2 / + $ATAB_RECT[3] + 4 / - 6 / - $ATAB_RECT[3] - 7`
    /// where `$ATAB_RECT = _GUICtrlTab_GetItemRect($tab, -1)` is the tab
    /// control's display rectangle (TCM_GETITEMRECT index -1). The rectangle is
    /// only known at runtime, so it is resolved here after all tab items were
    /// inserted; if Win32 refuses index -1 the standard header height is used.
    fn place_tab_background_labels(&self) {
        for (index, spec) in self.specs.iter().enumerate() {
            if spec.condition != crate::form::Condition::TabBkColor {
                continue;
            }
            let Some(label) = self.controls.get(index).copied().flatten() else {
                continue;
            };
            let Some(tab) = self
                .tabs
                .iter()
                .filter(|tab| tab.tab_index < index)
                .max_by_key(|tab| tab.tab_index)
            else {
                continue;
            };
            let Some(tab_hwnd) = self.controls.get(tab.tab_index).copied().flatten() else {
                continue;
            };
            let tab_spec = &self.specs[tab.tab_index];
            let mut display: RECT = unsafe { std::mem::zeroed() };
            let _ = unsafe {
                SendMessageW(
                    tab_hwnd,
                    TCM_GETITEMRECT,
                    usize::MAX, // -1 -> display rectangle
                    &mut display as *mut RECT as isize,
                )
            };
            // TCM_GETITEMRECT(-1) returns FALSE on this Windows version but
            // still fills the display rectangle (bottom = header height, 21);
            // the original `_GUICtrlTab_GetItemRect` also ignores the result
            // and reads the struct, so use the written value whenever valid.
            let top = if display.bottom > 0 && display.bottom < tab_spec.rect.h {
                display.bottom
            } else {
                // Fallback: standard tab row height at the current DPI.
                let dpi = unsafe {
                    let screen = GetDC(std::ptr::null_mut());
                    let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
                    ReleaseDC(std::ptr::null_mut(), screen);
                    if dpi <= 0 { 96 } else { dpi }
                };
                ((21.0 * dpi as f32) / 96.0).round() as i32
            };
            let x = tab_spec.rect.x + 2;
            let y = tab_spec.rect.y + top + 4;
            let w = tab_spec.rect.w - 6;
            let h = (tab_spec.rect.h - top - 7).max(1);
            self.set_rect(label, x, y, w, h);
        }
    }

    /// The kind of the control with Win32 id `id` (uses the spec index).
    pub fn kind_by_control_id(&self, id: u32) -> Option<Kind> {
        let index = id.checked_sub(CONTROL_ID_BASE)? as usize;
        self.specs.get(index).map(|spec| spec.kind)
    }

    /// React to `TCN_SELCHANGE` on a Tab control: show the selected page's
    /// controls and hide the other pages, mirroring AutoIt's tab handling.
    pub fn sync_tab_from_control(&self, id: u32) -> bool {
        let Some(index) = id.checked_sub(CONTROL_ID_BASE).map(|v| v as usize) else {
            return false;
        };
        if self.specs.get(index).map(|spec| spec.kind) != Some(Kind::Tab) {
            return false;
        }
        let Some(tab) = self.tabs.iter().find(|tab| tab.tab_index == index) else {
            return false;
        };
        let Some(tab_hwnd) = self.controls.get(index).copied().flatten() else {
            return false;
        };
        let selected = unsafe { SendMessageW(tab_hwnd, TCM_GETCURSEL, 0, 0) };
        let selected = if selected < 0 { 0 } else { selected as usize };
        self.apply_tab_page(tab, selected);
        true
    }

    fn apply_tab_page(&self, tab: &TabState, selected: usize) {
        for (page, controls) in tab.pages.iter().enumerate() {
            let show = page == selected;
            for &control_index in controls {
                if let Some(hwnd) = self.controls.get(control_index).copied().flatten() {
                    unsafe {
                        ShowWindow(hwnd, if show { SW_SHOW } else { SW_HIDE });
                    }
                }
            }
        }
    }

    /// Select a tab page programmatically (used by tests); the original
    /// selects pages with the mouse or `GUICtrlSetState(-1, $GUI_SHOW)`.
    pub fn select_tab(&self, tab_var: &str, page: usize) -> bool {
        let Some((index, _)) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)
        else {
            return false;
        };
        let Some(tab) = self.tabs.iter().find(|tab| tab.tab_index == index) else {
            return false;
        };
        if page >= tab.pages.len() {
            return false;
        }
        let Some(tab_hwnd) = self.controls.get(index).copied().flatten() else {
            return false;
        };
        unsafe {
            SendMessageW(tab_hwnd, 0x130C /* TCM_SETCURSEL */, page, 0);
        }
        self.apply_tab_page(tab, page);
        true
    }

    /// Currently selected page of a named tab control (`TCM_GETCURSEL`).
    pub fn tab_selected(&self, tab_var: &str) -> Option<usize> {
        let (index, _) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)?;
        let tab_hwnd = self.controls.get(index).copied().flatten()?;
        let selected = unsafe { SendMessageW(tab_hwnd, TCM_GETCURSEL, 0, 0) };
        if selected < 0 {
            None
        } else {
            Some(selected as usize)
        }
    }

    /// Number of tab pages (GUICtrlCreateTabItem with non-empty text).
    pub fn tab_page_count(&self, tab_var: &str) -> usize {
        self.specs
            .iter()
            .position(|spec| spec.var == tab_var && spec.kind == Kind::Tab)
            .and_then(|index| self.tabs.iter().find(|tab| tab.tab_index == index))
            .map(|tab| tab.pages.len())
            .unwrap_or(0)
    }

    /// Number of Win32 tab items inserted into a named tab control.
    pub fn tab_item_count(&self, tab_var: &str) -> usize {
        let Some((index, _)) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)
        else {
            return 0;
        };
        let Some(tab_hwnd) = self.controls.get(index).copied().flatten() else {
            return 0;
        };
        let count = unsafe {
            SendMessageW(tab_hwnd, 0x1304 /* TCM_GETITEMCOUNT */, 0, 0)
        };
        count.max(0) as usize
    }

    /// Whether every control of `page` is currently visible.
    pub fn tab_page_visible(&self, tab_var: &str, page: usize) -> bool {
        let Some((index, _)) = self
            .specs
            .iter()
            .enumerate()
            .find(|(_, spec)| spec.var == tab_var && spec.kind == Kind::Tab)
        else {
            return false;
        };
        let Some(tab) = self.tabs.iter().find(|tab| tab.tab_index == index) else {
            return false;
        };
        let Some(controls) = tab.pages.get(page) else {
            return false;
        };
        controls.iter().all(|&control_index| {
            self.controls
                .get(control_index)
                .copied()
                .flatten()
                .is_some_and(|hwnd| unsafe {
                    (GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & 0x1000_0000) != 0
                })
        })
    }

    fn install_tooltips(&mut self, resources: &Resources, lang: Lang) {
        let _ = resources;
        let class = wide("tooltips_class32");
        let tooltip = unsafe {
            CreateWindowExW(
                0x0000_0008, // WS_EX_TOPMOST
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                0,
                0,
                0,
                0,
                self.hwnd,
                std::ptr::null_mut(),
                self.hinstance,
                std::ptr::null(),
            )
        };
        if tooltip.is_null() {
            return;
        }
        self.tooltip = tooltip;
        let tip_width = 420isize;
        unsafe {
            SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, 0, tip_width);
        }
        for (index, spec) in self.specs.iter().enumerate() {
            let Some(control) = self.controls[index] else {
                continue;
            };
            let tip = spec.tooltip(lang);
            if tip.is_empty() {
                continue;
            }
            self.add_tip_tool(control, tip);
        }
    }

    /// Add a `TTF_IDISHWND | TTF_SUBCLASS` tool for `control` to this form's
    /// tooltip window and remember it in `TIP_TOOLS`.
    fn add_tip_tool(&self, control: HWND, text: &str) -> bool {
        if self.tooltip.is_null() {
            return false;
        }
        let mut buffer = wide(text);
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = toolinfo_size();
        info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        info.hwnd = self.hwnd;
        info.uId = control as usize;
        info.lpszText = buffer.as_mut_ptr();
        let added = unsafe {
            SendMessageW(
                self.tooltip,
                TTM_ADDTOOLW,
                0,
                &info as *const TTTOOLINFOW as isize,
            )
        };
        if added == 0 {
            return false;
        }
        TIP_TOOLS.with(|tools| {
            tools.borrow_mut().insert(
                control as isize,
                TipTool {
                    form: self.hwnd as isize,
                    tooltip: self.tooltip as isize,
                },
            );
        });
        true
    }

    /// Replace the text of an already registered tool via
    /// `TTM_UPDATETIPTEXTW` (the tooltip control copies the string).
    /// `TTM_UPDATETIPTEXTW` returns 0 even when the text was updated, so
    /// there is no meaningful result to check.
    fn update_tip_text(&self, control: HWND, text: &str) {
        if self.tooltip.is_null() {
            return;
        }
        let mut buffer = wide(text);
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = toolinfo_size();
        info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        info.hwnd = self.hwnd;
        info.uId = control as usize;
        info.lpszText = buffer.as_mut_ptr();
        unsafe {
            SendMessageW(
                self.tooltip,
                TTM_UPDATETIPTEXTW,
                0,
                &info as *const TTTOOLINFOW as isize,
            );
        }
    }

    /// Whether `control` has a tool registered on this form's tooltip window.
    fn tip_registered(&self, control: HWND) -> bool {
        TIP_TOOLS.with(|tools| {
            tools.borrow().get(&(control as isize)).is_some_and(|tool| {
                tool.form == self.hwnd as isize && tool.tooltip == self.tooltip as isize
            })
        })
    }

    fn install_menus(&mut self, menus: &'static [MenuSpec], lang: Lang) {
        let mut next_id = MENU_ID_BASE;
        for menu in menus {
            let handle = unsafe { CreatePopupMenu() };
            if handle.is_null() {
                continue;
            }
            for item in menu.items {
                let text = match lang {
                    Lang::German => item.text_de,
                    _ => item.text_en,
                };
                if item.separator || text.is_empty() {
                    unsafe {
                        let _ = AppendMenuW(handle, MF_SEPARATOR, 0, std::ptr::null());
                    }
                } else {
                    let text_wide = wide(text);
                    let id = next_id;
                    next_id += 1;
                    if !item.var.is_empty() {
                        self.menu_items.insert(item.var, id);
                    }
                    unsafe {
                        let flags = MF_STRING | if item.disabled { MF_GRAYED } else { 0 };
                        let _ = AppendMenuW(handle, flags, id as usize, text_wide.as_ptr());
                    }
                }
            }
            self.menu_handles.push(handle as usize);
        }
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

    /// The menu item variable for a `WM_COMMAND` id (20000+).
    pub fn menu_var_by_id(&self, id: u32) -> Option<&'static str> {
        self.menu_items
            .iter()
            .find(|(_, command)| **command == id)
            .map(|(var, _)| *var)
    }

    /// Take the HMENU whose owner variable is `owner_var`.
    pub fn menu_for_owner(&self, owner_var: &str) -> Option<HMENU> {
        for (menu_index, menu) in self.menus.iter().enumerate() {
            if menu.owner == owner_var {
                return self
                    .menu_handles
                    .get(menu_index)
                    .copied()
                    .map(|h| h as HMENU);
            }
        }
        None
    }

    /// Take the HMENU created for menu variable `menu_var` (e.g.
    /// `$MBUILDMENUCONTEXT`, which `SHOWMENU` displays for build-menu buttons).
    pub fn menu_for_var(&self, menu_var: &str) -> Option<HMENU> {
        for (menu_index, menu) in self.menus.iter().enumerate() {
            if menu.var == menu_var {
                return self
                    .menu_handles
                    .get(menu_index)
                    .copied()
                    .map(|h| h as HMENU);
            }
        }
        None
    }

    /// `GUICtrlSetData` / `GUICtrlSetState` for a menu item.
    pub fn set_menu_item(&self, menu_var: &str, item_var: &str, text: &str, enabled: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MF_BYCOMMAND, MF_GRAYED, MF_STRING, ModifyMenuW,
        };
        let (Some(menu), Some(&id)) = (self.menu_for_var(menu_var), self.menu_items.get(item_var))
        else {
            return;
        };
        let state = if enabled { MF_STRING } else { MF_STRING | MF_GRAYED };
        with_wide(text, |text| unsafe {
            ModifyMenuW(menu, id, MF_BYCOMMAND | state, id as usize, text);
        });
    }

    /// Show a named popup menu at the cursor (or below its owner control) and
    /// return the chosen command id.
    pub fn show_menu_var(&self, menu_var: &str, at_cursor: bool) -> Option<u32> {
        let menu = self.menu_for_var(menu_var)?;
        let anchor = self
            .menus
            .iter()
            .find(|m| m.var == menu_var)
            .and_then(|m| self.hwnd_by_var(m.owner));
        self.show_menu_handle(menu, anchor, at_cursor, &[])
    }

    /// [`Self::show_menu_at`] with `_GUICTRLMENU_SETITEMBMP`
    /// (`MENUITEMINFO` `MIIM_BITMAP` via [`set_menu_item_bitmaps`]) applied
    /// from `(command_id, HBITMAP)` pairs before `TrackPopupMenu`; the bitmaps
    /// are owned by this call: after the popup closes the item bitmaps are
    /// cleared and the handles are deleted (also when the menu cannot be
    /// resolved or the popup is cancelled), so later menus never reference
    /// freed handles. The old API is unchanged.
    pub fn show_menu_at_with_bitmaps(
        &self,
        owner_var: &str,
        at_cursor: bool,
        bitmaps: &[(u32, HBITMAP)],
    ) -> Option<u32> {
        let Some(menu) = self.menu_for_owner(owner_var) else {
            delete_menu_bitmaps(bitmaps);
            return None;
        };
        let anchor = self.hwnd_by_var(owner_var);
        self.show_menu_handle(menu, anchor, at_cursor, bitmaps)
    }

    /// [`Self::show_menu_var`] with menu-item bitmaps (see
    /// [`Self::show_menu_at_with_bitmaps`]).
    pub fn show_menu_var_with_bitmaps(
        &self,
        menu_var: &str,
        at_cursor: bool,
        bitmaps: &[(u32, HBITMAP)],
    ) -> Option<u32> {
        let Some(menu) = self.menu_for_var(menu_var) else {
            delete_menu_bitmaps(bitmaps);
            return None;
        };
        let anchor = self
            .menus
            .iter()
            .find(|m| m.var == menu_var)
            .and_then(|m| self.hwnd_by_var(m.owner));
        self.show_menu_handle(menu, anchor, at_cursor, bitmaps)
    }

    /// Current `MIIM_BITMAP` handle of a popup menu item addressed by its
    /// command id, for tests/evidence of [`set_menu_item_bitmaps`] and the
    /// `*_with_bitmaps` menu helpers.
    pub fn menu_item_bitmap(&self, menu_var: &str, item_id: u32) -> Option<isize> {
        let menu = self.menu_for_var(menu_var)?;
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_BITMAP;
        let ok = unsafe {
            GetMenuItemInfoW(menu, item_id, 0 /* MF_BYCOMMAND */, &mut info)
        };
        if ok == 0 || info.hbmpItem.is_null() {
            None
        } else {
            Some(info.hbmpItem as isize)
        }
    }

    fn show_menu_handle(
        &self,
        menu: HMENU,
        anchor: Option<HWND>,
        at_cursor: bool,
        bitmaps: &[(u32, HBITMAP)],
    ) -> Option<u32> {
        let (mut x, mut y) = (0i32, 0i32);
        unsafe {
            if at_cursor {
                let mut point: POINT = std::mem::zeroed();
                GetCursorPos(&mut point);
                x = point.x;
                y = point.y;
            } else if let Some(owner) = anchor {
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(owner, &mut rect);
                x = rect.left;
                y = rect.bottom;
            }
            // Applies the bitmaps and, on every exit path after the popup
            // closes, clears the item bitmaps and deletes the handles.
            let _cleanup = MenuBitmapCleanup::apply(menu, bitmaps);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            if command == 0 {
                None
            } else {
                Some(command as u32)
            }
        }
    }

    /// Show a menu at the cursor or at the bottom of its owner control.
    pub fn show_menu_at(&self, owner_var: &str, at_cursor: bool) -> Option<u32> {
        let menu = self.menu_for_owner(owner_var)?;
        self.show_menu_handle(menu, self.hwnd_by_var(owner_var), at_cursor, &[])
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
        let new = rgb.map_or(PaintBg::Default, PaintBg::Solid);
        let same = PAINT.with(|paint| {
            paint
                .borrow()
                .get(&(hwnd as isize))
                .is_some_and(|info| info.bg == new)
        });
        if same {
            return;
        }
        let (bg, brush) = match rgb {
            Some(color) => {
                let brush = unsafe { CreateSolidBrush(rgb_to_colorref(color)) as isize };
                (PaintBg::Solid(color), brush)
            }
            None => (PaintBg::Default, 0),
        };
        PAINT.with(|paint| {
            if let Some(info) = paint.borrow_mut().get_mut(&(hwnd as isize)) {
                info.bg = bg;
                info.brush = brush;
            }
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 1);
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

    /// Install a freshly created HBITMAP on `hwnd` via `message`
    /// (`STM_SETIMAGE` / `BM_SETIMAGE`), tracking it in
    /// [`Self::dynamic_bitmaps`]. A previously tracked dynamic bitmap of the
    /// same control is `DeleteObject`-ed; a static spec bitmap returned by
    /// the control is left untouched (it is not owned by this map).
    fn install_dynamic_bitmap(&self, hwnd: HWND, message: u32, bitmap: HBITMAP) -> bool {
        if bitmap.is_null() {
            return false;
        }
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            unsafe {
                let _ = DeleteObject(bitmap);
            }
            return false;
        }
        let mut bitmap = bitmap;
        if message == STM_SETIMAGE
            && let Some(copy) = unsafe { stretched_copy(hwnd, bitmap) }
        {
            unsafe { DeleteObject(bitmap) };
            bitmap = copy;
        }
        let key = hwnd as isize;
        let previous = self.dynamic_bitmaps.borrow_mut().remove(&key);
        unsafe {
            SendMessageW(hwnd, message, 0, bitmap as isize);
        }
        self.dynamic_bitmaps.borrow_mut().insert(key, bitmap);
        DYNAMIC_IMAGE_COUNT.with(|count| count.set(count.get() + 1));
        if let Some(previous) = previous
            && previous != bitmap
        {
            unsafe {
                let _ = DeleteObject(previous);
            }
            DYNAMIC_IMAGE_COUNT.with(|count| count.set(count.get().saturating_sub(1)));
        }
        true
    }

    /// `GUICtrlSetImage($ctrl, filename)` (real BS_BITMAP / SS_BITMAP image).
    /// The created bitmap is tracked as a dynamic bitmap (replaced bitmaps and
    /// the last one are deleted with the form).
    pub fn set_image(&self, var: &str, resources: &Resources, file: &str) {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return;
        };
        let Some(path) = resources.res_file(file) else {
            return;
        };
        let Some(bitmap) = load_hbitmap(&path) else {
            return;
        };
        let message = if spec.kind == Kind::Pic {
            STM_SETIMAGE
        } else {
            BM_SETIMAGE
        };
        self.install_dynamic_bitmap(hwnd, message, bitmap);
    }

    /// Set a control image from an arbitrary file path (BMP/PNG/JPEG through
    /// the `image` crate, **DDS** through `crate::icon_ui::decode_image`).
    ///
    /// Only `Kind::Pic` (`STM_SETIMAGE`) and `Kind::Button` (`BM_SETIMAGE`)
    /// are accepted. Returns `false` without touching the current image when
    /// the variable is unknown/inactive, the kind is unsupported, decoding
    /// fails, or the dimensions are `0` or `> 8192`.
    pub fn set_image_path(&self, var: &str, path: &Path) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        let message = match spec.kind {
            Kind::Pic => STM_SETIMAGE,
            Kind::Button => BM_SETIMAGE,
            _ => return false,
        };
        let Ok(decoded) = crate::icon_ui::decode_image(path) else {
            return false;
        };
        let Some(bitmap) = rgba_to_hbitmap(&decoded, None) else {
            return false;
        };
        self.install_dynamic_bitmap(hwnd, message, bitmap)
    }

    /// Set a control image from an RGBA image, keeping raw straight alpha
    /// (`None` background, like [`Self::set_image_path`]). See
    /// [`Self::set_image_rgba_on`] to flatten alpha onto a backdrop colour.
    /// Returns `false` (leaving the current image) for unsupported kinds or
    /// dimensions `0` / `> 8192`.
    pub fn set_image_rgba(&self, var: &str, image: &image::RgbaImage) -> bool {
        self.set_image_rgba_on(var, image, None)
    }

    /// Set a control image from an RGBA image, optionally flattening straight
    /// alpha onto `background = Some([r, g, b])` (transparent pixels become
    /// the backdrop colour, blended pixels are `(src*a + bg*(255-a)+127)/255`
    /// with alpha 255). `None` keeps raw BGRA/alpha bytes. Only `Kind::Pic`
    /// (`STM_SETIMAGE`) and `Kind::Button` (`BM_SETIMAGE`) are accepted;
    /// invalid dimensions (`0` or `> 8192`) return `false` without changing
    /// the current image.
    pub fn set_image_rgba_on(
        &self,
        var: &str,
        image: &image::RgbaImage,
        background: Option<[u8; 3]>,
    ) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        let message = match spec.kind {
            Kind::Pic => STM_SETIMAGE,
            Kind::Button => BM_SETIMAGE,
            _ => return false,
        };
        let Some(bitmap) = rgba_to_hbitmap(image, background) else {
            return false;
        };
        self.install_dynamic_bitmap(hwnd, message, bitmap)
    }

    /// Current bitmap handle of a `Kind::Pic` (`STM_GETIMAGE`) or `Kind::Button`
    /// (`BM_GETIMAGE`), for tests/evidence; `None` when the control is not an
    /// image control or currently holds no bitmap.
    pub fn image_bitmap_handle(&self, var: &str) -> Option<isize> {
        let (spec, hwnd) = self.active_control(var)?;
        let message = match spec.kind {
            Kind::Pic => STM_GETIMAGE,
            Kind::Button => BM_GETIMAGE,
            _ => return None,
        };
        let handle = unsafe { SendMessageW(hwnd, message, 0, 0) };
        (handle != 0).then_some(handle)
    }

    /// Read one pixel `[r, g, b, a]` from the 32-bit top-down DIB currently
    /// set on a `Kind::Pic` / `Kind::Button` control (tests/evidence helper
    /// for dynamic/static bitmap contents). `None` for unsupported controls,
    /// missing/non-DIB bitmaps or out-of-bounds coordinates.
    pub fn image_pixel(&self, var: &str, x: u32, y: u32) -> Option<[u8; 4]> {
        let handle = self.image_bitmap_handle(var)?;
        dib_pixel(handle as HBITMAP, x, y)
    }

    // ---- ComboBox -------------------------------------------------------

    pub fn combo_set_items(&self, var: &str, items: &[String], selected: Option<usize>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            SendMessageW(hwnd, 0x014B /* CB_RESETCONTENT */, 0, 0);
            for item in items {
                let buffer = wide(item);
                SendMessageW(
                    hwnd,
                    0x0143, /* CB_ADDSTRING */
                    0,
                    buffer.as_ptr() as isize,
                );
            }
            SendMessageW(
                hwnd,
                0x014E, /* CB_SETCURSEL */
                selected.unwrap_or(usize::MAX),
                0,
            );
        }
    }

    pub fn combo_selected(&self, var: &str) -> Option<usize> {
        let hwnd = self.hwnd_by_var(var)?;
        let index = unsafe {
            SendMessageW(hwnd, 0x0147 /* CB_GETCURSEL */, 0, 0)
        };
        if index < 0 {
            None
        } else {
            Some(index as usize)
        }
    }

    /// Show no combo item (`CB_SETCURSEL` with -1).
    pub fn combo_clear_selection(&self, var: &str) {
        self.combo_select(var, usize::MAX);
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

    pub fn combo_select(&self, var: &str, index: usize) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, 0x014E /* CB_SETCURSEL */, index, 0);
            }
        }
    }

    // ---- ComboBoxEx (`ComboBoxEx32`) ------------------------------------

    /// The inner `ComboBox` child that `ComboBoxEx32` creates automatically.
    ///
    /// `_GUICtrlComboBoxEx_*` wraps the same ComboBox item APIs (`CB_*`), so
    /// the port sends those messages to the inner combo exactly like the
    /// AutoIt UDF does.
    fn comboex_inner(&self, var: &str) -> Option<HWND> {
        let hwnd = self.hwnd_by_var(var)?;
        let child = unsafe {
            GetWindow(hwnd, 5 /* GW_CHILD */)
        };
        if child.is_null() { None } else { Some(child) }
    }

    /// `_GUICtrlComboBoxEx_AddString` (text-only item; item parameters such as
    /// the projectile GUID are tracked by the owning editor).
    ///
    /// Inserts a real ComboBoxEx item with `CBEM_INSERTITEMW` on the
    /// `ComboBoxEx32` window. Sending `CB_ADDSTRING` to the *inner* ComboBox
    /// desynchronises the ComboBoxEx and corrupts the heap when the control is
    /// destroyed (reproduced with the Vehicle editor, `STATUS_HEAP_CORRUPTION`);
    /// reads/selection (`CB_GETCURSEL`/`CB_SETCURSEL` on the inner combo) stay
    /// in sync because the inner combo shares the item list.
    pub fn comboex_add_string(&self, var: &str, text: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let mut buffer = wide(text);
        unsafe {
            let mut item: COMBOBOXEXITEMW = std::mem::zeroed();
            item.mask = 0x0001 /* CBEIF_TEXT */;
            item.iItem = -1; // append
            item.pszText = buffer.as_mut_ptr();
            item.cchTextMax = buffer.len() as i32;
            SendMessageW(
                hwnd,
                CBEM_INSERTITEMW,
                0,
                &mut item as *mut COMBOBOXEXITEMW as isize,
            );
        }
    }

    /// `_GUICtrlComboBoxEx_ResetContent` + add all strings (`CBEM_DELETEITEM`
    /// is `CB_DELETESTRING` sent to the ComboBoxEx window).
    pub fn comboex_set_items(&self, var: &str, items: &[String], selected: Option<usize>) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            while SendMessageW(hwnd, 0x0144 /* CB_DELETESTRING */, 0, 0) >= 0 {}
        }
        for item in items {
            self.comboex_add_string(var, item);
        }
        if let Some(index) = selected {
            self.comboex_select(var, index);
        }
    }

    /// `_GUICtrlComboBoxEx_GetCurSel` (None when nothing is selected).
    pub fn comboex_selected(&self, var: &str) -> Option<usize> {
        let combo = self.comboex_inner(var)?;
        let index = unsafe {
            SendMessageW(combo, 0x0147 /* CB_GETCURSEL */, 0, 0)
        };
        if index < 0 {
            None
        } else {
            Some(index as usize)
        }
    }

    /// `_GUICtrlComboBoxEx_SetCurSel`.
    pub fn comboex_select(&self, var: &str, index: usize) {
        if let Some(combo) = self.comboex_inner(var) {
            unsafe {
                SendMessageW(combo, 0x014E /* CB_SETCURSEL */, index, 0);
            }
        }
    }

    /// Clear the selection (`CB_SETCURSEL` with `-1`, the state of a ComboBox
    /// for which no `ProjectileAsset` was loaded).
    pub fn comboex_clear_selection(&self, var: &str) {
        if let Some(combo) = self.comboex_inner(var) {
            unsafe {
                SendMessageW(combo, 0x014E /* CB_SETCURSEL */, usize::MAX, 0);
            }
        }
    }

    /// `_GUICtrlComboBoxEx_GetCount`.
    pub fn comboex_count(&self, var: &str) -> usize {
        match self.comboex_inner(var) {
            Some(combo) => {
                let count = unsafe {
                    SendMessageW(combo, 0x0146 /* CB_GETCOUNT */, 0, 0)
                };
                count.max(0) as usize
            }
            None => 0,
        }
    }

    // ---- ListView -------------------------------------------------------

    pub fn listview_set_columns(&self, var: &str, columns: &[(&str, i32)]) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            SendMessageW(hwnd, LVM_DELETEALLITEMS, 0, 0);
            list_order::reset(hwnd);
            clear_listview_colors(hwnd);
            // Remove existing columns by resetting: delete columns is not
            // required for the forms in this round (columns are set once).
            for (index, (label, width)) in columns.iter().enumerate() {
                let mut text = wide(label);
                let mut item: LVCOLUMNW = std::mem::zeroed();
                item.mask = LVCF_TEXT | LVCF_WIDTH;
                item.cx = *width;
                item.pszText = text.as_mut_ptr();
                SendMessageW(
                    hwnd,
                    LVM_INSERTCOLUMNW,
                    index,
                    &item as *const LVCOLUMNW as isize,
                );
            }
        }
    }

    pub fn listview_clear(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, LVM_DELETEALLITEMS, 0, 0);
            }
            list_order::reset(hwnd);
            // Row indices are gone with the items: drop stored row colours.
            clear_listview_colors(hwnd);
        }
    }

    pub fn listview_add_row(&self, var: &str, cells: &[String]) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let mut first = wide(cells.first().map(String::as_str).unwrap_or(""));
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = LVIF_TEXT;
            // A row added while an icon image list is attached starts with
            // iImage = -1 (otherwise ListView would show image 0 until an icon
            // is assigned explicitly).
            if listview_has_icon_list(hwnd) {
                item.mask |= LVIF_IMAGE;
                item.iImage = -1;
            }
            item.iItem = SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) as i32;
            item.iSubItem = 0;
            item.pszText = first.as_mut_ptr();
            let row =
                SendMessageW(hwnd, LVM_INSERTITEMW, 0, &item as *const LVITEMW as isize) as i32;
            if row < 0 {
                return;
            }
            if !list_order::added(hwnd, row as usize) {
                insert_listview_row(hwnd, row as usize);
            }
            for (column, cell) in cells.iter().enumerate().skip(1) {
                let mut text = wide(cell);
                let mut sub: LVITEMW = std::mem::zeroed();
                sub.iSubItem = column as i32;
                sub.pszText = text.as_mut_ptr();
                sub.mask = LVIF_TEXT;
                SendMessageW(
                    hwnd,
                    LVM_SETITEMTEXTW,
                    row as usize,
                    &sub as *const LVITEMW as isize,
                );
                // GUICtrlCreateListViewItem widens a column to its text; these
                // two lists keep that width for their hidden-looking ID columns.
                if matches!(var, "$LTARGETLIST" | "$LPRODUCTLISTS") {
                    let needed = SendMessageW(
                        hwnd,
                        0x1057, /* LVM_GETSTRINGWIDTHW */
                        0,
                        text.as_ptr() as isize,
                    ) + 12;
                    if needed > SendMessageW(hwnd, 0x101D /* LVM_GETCOLUMNWIDTH */, column, 0) {
                        SendMessageW(hwnd, LVM_SETCOLUMNWIDTH, column, needed);
                    }
                }
            }
        }
    }

    pub fn listview_count(&self, var: &str) -> usize {
        match self.hwnd_by_var(var) {
            Some(hwnd) => unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) as usize },
            None => 0,
        }
    }

    pub fn listview_selected(&self, var: &str) -> Option<usize> {
        let hwnd = self.hwnd_by_var(var)?;
        let index =
            unsafe { SendMessageW(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
        (index >= 0).then(|| list_order::row_at(hwnd, index as usize))
    }

    pub fn listview_select(&self, var: &str, index: usize) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            // Clear every item's selected/focused/cut state individually:
            // `LVM_SETITEMSTATE(-1, NULL)` is ignored by some versions of the
            // common control, which left the previous row selected alongside
            // the new one (so `listview_selected` kept returning the old row).
            let count = SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0).max(0) as usize;
            let mut clear: LVITEMW = std::mem::zeroed();
            clear.stateMask = 0x0002 /* LVIS_SELECTED */
                | 0x0001 /* LVIS_FOCUSED */
                | 0x0008 /* LVIS_CUT */;
            clear.state = 0;
            for item_index in 0..count {
                SendMessageW(
                    hwnd,
                    LVM_SETITEMSTATE,
                    item_index,
                    &clear as *const LVITEMW as isize,
                );
            }
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0x0002 /* LVIS_SELECTED */ | 0x0001 /* LVIS_FOCUSED */;
            item.state = 0x0002 | 0x0001;
            let index = list_order::position(hwnd, index);
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                index,
                &item as *const LVITEMW as isize,
            );
            SendMessageW(hwnd, LVM_ENSUREVISIBLE, index, 0);
        }
    }

    pub fn listview_delete_selected(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let removed = self.listview_selected_rows(var);
        loop {
            let index =
                unsafe { SendMessageW(hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
            if index < 0 {
                break;
            }
            unsafe {
                SendMessageW(hwnd, LVM_DELETEITEM, index as usize, 0);
            }
        }
        // Keep stored row colours attached to the rows that remain.
        remove_listview_rows(hwnd, &removed);
        list_order::removed(hwnd, &removed);
    }

    /// `_GUICtrlListView_DeleteItem`.
    pub fn listview_delete_row(&self, var: &str, row: usize) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(hwnd, LVM_DELETEITEM, list_order::position(hwnd, row), 0);
            }
            remove_listview_rows(hwnd, &[row]);
            list_order::removed(hwnd, &[row]);
        }
    }

    /// Read the text of a ListView cell (`_GUICtrlListView_GetItemText`),
    /// used by the application for GUID/Pos/list columns.
    pub fn listview_cell(&self, var: &str, row: usize, column: usize) -> String {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return String::new();
        };
        unsafe {
            let mut buffer = vec![0u16; 512];
            let mut item: LVITEMW = std::mem::zeroed();
            item.iSubItem = column as i32;
            item.pszText = buffer.as_mut_ptr();
            item.cchTextMax = buffer.len() as i32;
            let len = SendMessageW(
                hwnd,
                0x1073, /* LVM_GETITEMTEXTW */
                list_order::position(hwnd, row),
                &mut item as *mut LVITEMW as isize,
            );
            String::from_utf16_lossy(&buffer[..len.max(0) as usize])
        }
    }

    /// All rows of a ListView (`_GUICtrlListView_GetItemTextArray`).
    pub fn listview_cells(&self, var: &str, row: usize, columns: usize) -> Vec<String> {
        (0..columns)
            .map(|column| self.listview_cell(var, row, column))
            .collect()
    }

    /// `_GUICtrlListView_SetItemText($lv, $row, $text, $column)`.
    pub fn listview_set_cell(&self, var: &str, row: usize, column: usize, text: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let mut buffer = wide(text);
            let mut item: LVITEMW = std::mem::zeroed();
            item.iSubItem = column as i32;
            item.pszText = buffer.as_mut_ptr();
            item.mask = LVIF_TEXT;
            SendMessageW(
                hwnd,
                LVM_SETITEMTEXTW,
                list_order::position(hwnd, row),
                &item as *const LVITEMW as isize,
            );
        }
    }

    /// Enable `LVS_EX_CHECKBOXES` on a ListView (in addition to
    /// `LVS_EX_FULLROWSELECT`), e.g. for the `QUICKCHOICE` dialog.
    pub fn listview_enable_checkboxes(&self, var: &str) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(
                    hwnd,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    0,
                    (0x20 /* LVS_EX_FULLROWSELECT */ | 0x4/* LVS_EX_CHECKBOXES */) as isize,
                );
            }
        }
    }

    /// `_GUICtrlListView_GetItemChecked` (state image index 2 = checked).
    pub fn listview_is_checked(&self, var: &str, row: usize) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        let row = list_order::position(hwnd, row);
        let state = unsafe {
            SendMessageW(hwnd, 0x102C /* LVM_GETITEMSTATE */, row, 0xF000)
        };
        (state >> 12) == 2
    }

    /// `_GUICtrlListView_SetItemChecked`.
    pub fn listview_set_checked(&self, var: &str, row: usize, checked: bool) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = 0xF000; // LVIS_STATEIMAGEMASK
            item.state = if checked { 2 << 12 } else { 1 << 12 };
            SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                list_order::position(hwnd, row),
                &item as *const LVITEMW as isize,
            );
        }
    }

    /// Add or remove `LVS_SINGLESEL`.
    pub fn listview_allow_multi_select(&self, var: &str, allow: bool) {
        const LVS_SINGLESEL: isize = 0x0004;
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let style = if allow {
                style & !LVS_SINGLESEL
            } else {
                style | LVS_SINGLESEL
            };
            SetWindowLongPtrW(hwnd, GWL_STYLE, style);
        }
    }

    /// All rows with `LVIS_SELECTED` set, in ascending order.
    pub fn listview_selected_rows(&self, var: &str) -> Vec<usize> {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        let mut start = usize::MAX; // -1: first matching item
        loop {
            let next =
                unsafe { SendMessageW(hwnd, LVM_GETNEXTITEM, start, LVNI_SELECTED as isize) };
            if next < 0 {
                break;
            }
            rows.push(list_order::row_at(hwnd, next as usize));
            start = next as usize;
        }
        rows.sort_unstable();
        rows
    }

    /// `_GUICtrlListView_SetColumnWidth($lv, $column, $width)`.
    pub fn listview_set_column_width(&self, var: &str, column: usize, width: i32) {
        if let Some(hwnd) = self.hwnd_by_var(var) {
            unsafe {
                SendMessageW(
                    hwnd,
                    0x101E, /* LVM_SETCOLUMNWIDTH */
                    column,
                    width as isize,
                );
            }
        }
    }

    /// Paint one ListView row (report view) with a background colour.
    ///
    /// `rgb` uses the same `0x00RRGGBB` RGB convention as `ControlSpec::bg`
    /// and [`Self::set_bk_color_var`] (upper bits are ignored); it is
    /// converted to a GDI `COLORREF` internally. The parent form answers the
    /// ListView's `NM_CUSTOMDRAW`: `CDDS_PREPAINT` returns
    /// `CDRF_NOTIFYITEMDRAW`, `CDDS_ITEMPREPAINT` sets `clrTextBk` for a
    /// coloured row and returns `CDRF_NEWFONT`; uncoloured rows (and
    /// ListViews with no colours) keep `CDRF_DODEFAULT`.
    ///
    /// Pass `u32::MAX` to clear the colour of just this row (equivalent to
    /// [`Self::listview_clear_row_color`]). Stored colours are dropped by
    /// [`Self::listview_clear`]/[`Self::listview_set_columns`], re-indexed by
    /// [`Self::listview_delete_selected`], and released when the ListView or
    /// its form is destroyed.
    pub fn listview_set_row_color(&self, var: &str, row: usize, rgb: u32) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        if rgb == u32::MAX {
            self.listview_clear_row_color(var, row);
            return;
        }
        let key = hwnd as isize;
        let form = self.hwnd as isize;
        LISTVIEW_COLORS.with(|colors| {
            let mut colors = colors.borrow_mut();
            let state = colors.entry(key).or_insert_with(|| ListViewColorState {
                form,
                rows: HashMap::new(),
            });
            state.form = form;
            state.rows.insert(row, rgb & 0x00FF_FFFF);
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Draw the rows with one of `values` in `column` bold and dark blue.
    pub fn listview_strong_rows(&self, var: &str, column: usize, values: HashSet<String>) {
        if let Some(list) = self.hwnd_by_var(var) {
            strong_rows::set(list, column, values);
            unsafe {
                InvalidateRect(list, std::ptr::null(), 0);
            }
        }
    }

    /// Clear the stored background colour of one ListView row (the row is
    /// drawn with the default background again).
    pub fn listview_clear_row_color(&self, var: &str, row: usize) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let key = hwnd as isize;
        LISTVIEW_COLORS.with(|colors| {
            let mut colors = colors.borrow_mut();
            if let Some(state) = colors.get_mut(&key) {
                state.rows.remove(&row);
                if state.rows.is_empty() {
                    colors.remove(&key);
                }
            }
        });
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Remove every stored row colour of a ListView.
    pub fn listview_clear_row_colors(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        clear_listview_colors(hwnd);
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// The stored RGB (`0x00RRGGBB`) background colour of a ListView row, if
    /// one was set with [`Self::listview_set_row_color`].
    pub fn listview_row_color(&self, var: &str, row: usize) -> Option<u32> {
        let hwnd = self.hwnd_by_var(var)?;
        LISTVIEW_COLORS.with(|colors| {
            colors
                .borrow()
                .get(&(hwnd as isize))
                .and_then(|state| state.rows.get(&row).copied())
        })
    }

    // ---- ListView row icons (small image list) --------------------------

    /// Enable the `LVSIL_SMALL` image list used for per-row ListView icons.
    ///
    /// Creates `ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, 0, 4)`
    /// and attaches it with `LVM_SETIMAGELIST`. `size` is clamped to `8..=64`;
    /// when [`Self::listview_set_item_icon`] auto-enables icons it uses **16**
    /// (the size of the shipped `lv_mod.bmp`/`lv_package.bmp` list icons).
    /// Existing rows are reset to `iImage = -1` so they stay blank until an
    /// icon is assigned (otherwise ListView would show image 0 on every row
    /// once the first image is added).
    ///
    /// Calling it again with the same size is a no-op; a different size
    /// recreates the image list (rows are reset and the file cache is
    /// cleared). Returns `false` when the control is missing or
    /// `ImageList_Create` fails.
    pub fn listview_enable_icons(&self, var: &str, size: u32) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        if spec.kind != Kind::ListView {
            return false;
        }
        let size = size.clamp(8, 64);
        let key = hwnd as isize;
        let same = LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&key)
                .is_some_and(|state| state.size == size && state.image_list != 0)
        });
        if same {
            return true;
        }
        let image_list =
            unsafe { ImageList_Create(size as i32, size as i32, ILC_COLOR32 | ILC_MASK, 0, 4) };
        if image_list == 0 {
            return false;
        }
        let form = self.hwnd as isize;
        let old_state = LISTVIEW_ICONS.with(|icons| icons.borrow_mut().remove(&key));
        unsafe {
            // Attach the new image list (the previous handle is returned).
            let _previous = SendMessageW(hwnd, LVM_SETIMAGELIST, LVSIL_SMALL as usize, image_list);
        }
        if let Some(old) = old_state {
            if old.image_list != 0 && old.image_list != image_list {
                unsafe {
                    ImageList_Destroy(old.image_list);
                }
            }
        }
        // Keep existing rows blank until icons are assigned explicitly.
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        for row in 0..row_count {
            let _ = set_listview_item_image(hwnd, row, -1);
        }
        LISTVIEW_ICONS.with(|icons| {
            icons.borrow_mut().insert(
                key,
                ListViewIconState {
                    form,
                    image_list,
                    size,
                    files: HashMap::new(),
                },
            );
        });
        true
    }

    /// Alias of [`Self::listview_enable_icons`] for the raw RGBA ImageList
    /// plumbing (`ADDTOIMAGELIST` / `_CREATEIMAGELIST`, 43185–43254): creates
    /// the shared `LVSIL_SMALL` 32bpp `HIMAGELIST` at `size×size` (clamped
    /// `8..=64`, default auto-enable size 16) used by both the file-based and
    /// RGBA icon APIs. Same size is a no-op; a different size recreates the
    /// list (rows reset to blank, file cache cleared). Returns `false` for
    /// unknown/inactive vars, non-ListView controls or `ImageList_Create`
    /// failure.
    pub fn listview_enable_icon_images(&self, var: &str, size: u32) -> bool {
        self.listview_enable_icons(var, size)
    }

    /// Add one raw RGBA icon image to the ListView's shared `LVSIL_SMALL`
    /// image list and return its new image index (`ADDTOIMAGELIST` style
    /// caching for callers: cache `GUID -> index` and reuse it with
    /// [`Self::listview_set_item_icon_index`]).
    ///
    /// The image is scaled to the enabled square icon size with a Triangle
    /// filter, uploaded as a 32-bit top-down BGRA DIB with straight alpha and
    /// added through `ImageList_Add` (the temporary DIB is deleted; the image
    /// list copies the pixels). File-based [`Self::listview_set_item_icon`]
    /// and raw adds share the same `ImageList`, so indices continue from each
    /// other. Unlike [`Self::listview_set_item_icon`] (which auto-enables
    /// 16×16 on first use), this returns `None` for an unknown/inactive var,
    /// a non-ListView control, invalid image dimensions (`0` or `> 8192`), a
    /// failed `ImageList_Add`, or a failed 16×16 auto-enable; on success the
    /// image list is enabled (16×16) if it was not yet attached.
    pub fn listview_add_item_icon_rgba(&self, var: &str, image: &image::RgbaImage) -> Option<i32> {
        let (spec, hwnd) = self.active_control(var)?;
        if spec.kind != Kind::ListView {
            return None;
        }
        if !listview_has_icon_list(hwnd) && !self.listview_enable_icons(var, 16) {
            return None;
        }
        let key = hwnd as isize;
        let (image_list, size) = LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&key)
                .map(|state| (state.image_list, state.size))
        })?;
        image_list_add_rgba(image_list, image, size)
    }

    /// Assign a raw RGBA icon to one ListView row: adds the image with
    /// [`Self::listview_add_item_icon_rgba`] (auto-enabling 16×16 icons when
    /// needed) and sets the row's `iImage` to the returned index. Only
    /// `LVIF_IMAGE` is written, so cell text, check state and selection are
    /// preserved. Returns `false` for invalid control/row/image.
    pub fn listview_set_item_icon_rgba(
        &self,
        var: &str,
        row: usize,
        image: &image::RgbaImage,
    ) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        if spec.kind != Kind::ListView {
            return false;
        }
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= row_count {
            return false;
        }
        let Some(index) = self.listview_add_item_icon_rgba(var, image) else {
            return false;
        };
        self.listview_set_item_icon_index(var, row, index)
    }

    /// Assign an existing small-image-list index (as returned by
    /// [`Self::listview_add_item_icon_rgba`] or shared with a file-based icon)
    /// to one ListView row without adding a new image (`iImage` only via
    /// `LVM_SETITEMW`). Returns `false` for an
    /// unknown/inactive control, a non-ListView, an invalid row, a negative
    /// index, or an index not present in the attached image list (including
    /// when icons are not enabled).
    pub fn listview_set_item_icon_index(&self, var: &str, row: usize, index: i32) -> bool {
        let Some((spec, hwnd)) = self.active_control(var) else {
            return false;
        };
        if spec.kind != Kind::ListView || index < 0 {
            return false;
        }
        let key = hwnd as isize;
        let image_list = match LISTVIEW_ICONS
            .with(|icons| icons.borrow().get(&key).map(|state| state.image_list))
        {
            Some(image_list) if image_list != 0 => image_list,
            _ => return false,
        };
        let image_count = unsafe { ImageList_GetImageCount(image_list) };
        if image_count < 0 || index >= image_count {
            return false;
        }
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= row_count {
            return false;
        }
        if !set_listview_item_image(hwnd, list_order::position(hwnd, row), index) {
            return false;
        }
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        true
    }

    /// Assign a small icon to one ListView row.
    ///
    /// `file` is a resource file name
    /// resolved through [`Resources::res_file`] (BMP/PNG/JPEG decoded with
    /// the `image` crate, like [`Self::set_image`]); the image is scaled to
    /// the control's square icon size (16×16 by default, or the `size` passed
    /// to [`Self::listview_enable_icons`]) as a 32-bit BGRA DIB with straight
    /// alpha and added with `ImageList_Add`.
    ///
    /// Identical file names (case-insensitive) share one image index per
    /// ListView (`file -> index` cache). Only `LVIF_IMAGE` is written with
    /// `LVM_SETITEMW`, so cell text, check state and selection are preserved.
    /// Returns `false` for an unknown control/row, an unresolvable/undecodable
    /// file or a failed `ImageList_Add`.
    pub fn listview_set_item_icon(
        &self,
        var: &str,
        row: usize,
        file: &str,
        resources: &Resources,
    ) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        let row_count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= row_count {
            return false;
        }
        let name = file.trim();
        if name.is_empty() {
            return false;
        }
        let key = hwnd as isize;
        if !listview_has_icon_list(hwnd) && !self.listview_enable_icons(var, 16) {
            return false;
        }
        let cache_key = name.to_ascii_lowercase();
        let cached = LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&key)
                .and_then(|state| state.files.get(&cache_key).copied())
        });
        let index = match cached {
            Some(index) => index,
            None => {
                let Some(path) = resources.res_file(name) else {
                    return false;
                };
                let size = LISTVIEW_ICONS.with(|icons| {
                    icons
                        .borrow()
                        .get(&key)
                        .map(|state| state.size)
                        .unwrap_or(16)
                }) as i32;
                let Some(bitmap) = load_icon_hbitmap(&path, size) else {
                    return false;
                };
                let index = LISTVIEW_ICONS.with(|icons| {
                    let icons = icons.borrow();
                    match icons.get(&key) {
                        Some(state) => unsafe {
                            ImageList_Add(state.image_list, bitmap, std::ptr::null_mut())
                        },
                        None => -1,
                    }
                });
                unsafe {
                    DeleteObject(bitmap);
                }
                if index < 0 {
                    return false;
                }
                let cached_ok = LISTVIEW_ICONS.with(|icons| {
                    let mut icons = icons.borrow_mut();
                    match icons.get_mut(&key) {
                        Some(state) => {
                            state.files.insert(cache_key, index);
                            true
                        }
                        None => false,
                    }
                });
                if !cached_ok {
                    return false;
                }
                index
            }
        };
        if !set_listview_item_image(hwnd, list_order::position(hwnd, row), index) {
            return false;
        }
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        true
    }

    /// Remove the icon assignment of one ListView row (`iImage = -1`). The
    /// image list and its loaded-file cache stay attached, so later icon
    /// assignments reuse the same indices.
    pub fn listview_clear_item_icon(&self, var: &str, row: usize) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= count {
            return;
        }
        let _ = set_listview_item_image(hwnd, list_order::position(hwnd, row), -1);
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Remove every row icon assignment of a ListView (`iImage = -1` on all
    /// rows); the small image list and file cache stay attached so later icon
    /// assignments keep sharing indices.
    pub fn listview_clear_item_icons(&self, var: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        let count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        for row in 0..count {
            let _ = set_listview_item_image(hwnd, row, -1);
        }
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    /// Current small-image-list index of a ListView row, or `None` when no
    /// small image list is enabled, the row has no icon (`iImage = -1`) or
    /// the control/row is invalid.
    pub fn listview_item_icon(&self, var: &str, row: usize) -> Option<i32> {
        let hwnd = self.hwnd_by_var(var)?;
        if !listview_has_icon_list(hwnd) {
            return None;
        }
        let count = unsafe { SendMessageW(hwnd, LVM_GETITEMCOUNT, 0, 0) }.max(0) as usize;
        if row >= count {
            return None;
        }
        let mut item: LVITEMW = unsafe { std::mem::zeroed() };
        item.mask = LVIF_IMAGE;
        item.iItem = list_order::position(hwnd, row) as i32;
        item.iSubItem = 0;
        item.iImage = -1;
        let ok = unsafe { SendMessageW(hwnd, LVM_GETITEMW, 0, &mut item as *mut LVITEMW as isize) };
        if ok == 0 {
            return None;
        }
        (item.iImage >= 0).then_some(item.iImage)
    }

    /// Whether a `LVSIL_SMALL` image list created by
    /// [`Self::listview_enable_icons`] is currently attached to the ListView.
    pub fn listview_has_icons(&self, var: &str) -> bool {
        match self.hwnd_by_var(var) {
            Some(hwnd) => listview_has_icon_list(hwnd),
            None => false,
        }
    }

    /// Number of images stored in the ListView's small image list (0 when
    /// icons are not enabled).
    pub fn listview_image_list_count(&self, var: &str) -> usize {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return 0;
        };
        LISTVIEW_ICONS.with(|icons| {
            icons
                .borrow()
                .get(&(hwnd as isize))
                .map(|state| unsafe { ImageList_GetImageCount(state.image_list) }.max(0) as usize)
                .unwrap_or(0)
        })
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

    /// Whether the form currently has `WS_EX_TOPMOST` set (after
    /// [`Self::set_topmost`](Self::set_topmost)).
    pub fn is_topmost(&self) -> bool {
        if self.hwnd.is_null() {
            return false;
        }
        unsafe { (GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST) != 0 }
    }

    /// Register a native tooltip for a control at runtime. Forms always own a
    /// `tooltips_class32` window, so controls created without a
    /// `ControlSpec::tooltip_*` text can gain a `TTF_IDISHWND |
    /// TTF_SUBCLASS` tool after creation; an already registered control just
    /// gets its text updated. Returns `true` when the control has a tool
    /// registered on this form's tooltip window.
    pub fn ensure_tip(&self, var: &str, text: &str) -> bool {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return false;
        };
        if self.tooltip.is_null() {
            return false;
        }
        if self.tip_registered(hwnd) {
            self.update_tip_text(hwnd, text);
            true
        } else {
            self.add_tip_tool(hwnd, text)
        }
    }

    /// Whether a control has a registered native tooltip (from its
    /// `ControlSpec::tooltip_*` at creation or added with
    /// [`Self::ensure_tip`] / [`Self::update_tip`]).
    pub fn has_tip(&self, var: &str) -> bool {
        self.hwnd_by_var(var)
            .is_some_and(|hwnd| self.tip_registered(hwnd))
    }

    /// Text currently registered for a control's native tooltip (`None` when
    /// the control has no tool registered).
    pub fn tip_text(&self, var: &str) -> Option<String> {
        let hwnd = self.hwnd_by_var(var)?;
        if !self.tip_registered(hwnd) {
            return None;
        }
        let mut buffer = vec![0u16; 4096];
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = toolinfo_size();
        info.hwnd = self.hwnd;
        info.uId = hwnd as usize;
        info.lpszText = buffer.as_mut_ptr();
        let found = unsafe {
            SendMessageW(
                self.tooltip,
                TTM_GETTOOLINFOW,
                0,
                &info as *const TTTOOLINFOW as isize,
            )
        };
        if found == 0 {
            return None;
        }
        let len = buffer
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..len]))
    }

    /// The `tooltips_class32` window owned by this form (`null` if creation
    /// failed), for diagnostics such as `TTM_GETTOOLCOUNT` /
    /// `TTM_GETMAXTIPWIDTH`.
    pub fn tooltip_hwnd(&self) -> HWND {
        self.tooltip
    }

    /// Update a tooltip after a language switch or a dynamic text change.
    /// Works for controls that had a `ControlSpec` tooltip at creation and
    /// for tips added at runtime; a control without a tool gets one
    /// registered on demand (see [`Self::ensure_tip`]).
    pub fn update_tip(&self, var: &str, text: &str) {
        let Some(hwnd) = self.hwnd_by_var(var) else {
            return;
        };
        if self.tooltip.is_null() {
            return;
        }
        if self.tip_registered(hwnd) {
            self.update_tip_text(hwnd, text);
        } else {
            self.add_tip_tool(hwnd, text);
        }
    }
}

// ---------------------------------------------------------------------------
// LOADGLOBALIMAGES context-menu bitmaps (`SCALEFILETOHBITMAP` consumers)
// ---------------------------------------------------------------------------

/// `LOADGLOBALIMAGES` (43345–43352): source order and size (32×32).
pub const GLOBAL_MENU_IMAGE_FILES: [&str; 6] = [
    "bt_newmenu_cm.png",
    "bt_newmenu_cp.png",
    "flag_moderate.bmp",
    "flag_colony01.bmp",
    "flag_arctic.bmp",
    "flag_africa.bmp",
];

/// `SESSIONMENUS` 76775–76781 `$MSESSIONCONTEXT` items and `$ICO_FLAG0..3`
/// files (`flag_moderate/colony01/arctic/africa`) in source position order.
pub const SESSION_MENU_BITMAP_FILES: [(&str, &str); 4] = [
    ("$M_BM_ADDMODERATE", "flag_moderate.bmp"),
    ("$M_BM_ADDCOLONY", "flag_colony01.bmp"),
    ("$M_BM_ADDARCTIC", "flag_arctic.bmp"),
    ("$M_BM_ADDAFRICA", "flag_africa.bmp"),
];

/// `FARMCREATECUSTOMMENUS` 66127–66129 `$MBUILDMENUCONTEXT` items 0/1 and
/// `$ICO_1_CUSTOM_MENUS` / `$ICO_2_CUSTOM_MENUS`.
pub const BUILD_MENU_BITMAP_FILES: [(&str, &str); 2] = [
    ("$M_BM_ADDSUBMENU", "bt_newmenu_cm.png"),
    ("$M_BM_ADDPRODCHAIN", "bt_newmenu_cp.png"),
];

/// `LOADGLOBALIMAGES` (43345–43352): `SCALEFILETOHBITMAP(file, 32, 32)` for
/// the six global context-menu icons resolved through [`Resources::res_file`].
/// Returns `(file name, tracked HBITMAP)` for each readable file in source
/// order; free with [`delete_tracked_bitmap`] or hand to the `*_with_bitmaps`
/// menu helpers. Missing/undecodable files are skipped.
pub fn load_global_image_bitmaps(resources: &Resources) -> Vec<(&'static str, HBITMAP)> {
    GLOBAL_MENU_IMAGE_FILES
        .iter()
        .filter_map(|file| {
            let path = resources.res_file(file)?;
            let bitmap = scale_file_to_hbitmap(&path, 32, 32)?;
            Some((*file, bitmap))
        })
        .collect()
}

/// Build `(menu command id, tracked HBITMAP)` pairs for the menu-bitmap
/// consumers of `LOADGLOBALIMAGES` (`_GUICTRLMENU_SETITEMBMP` 18968–18974):
/// `entries` are `(menu item var, res file name)` pairs (for example
/// [`SESSION_MENU_BITMAP_FILES`] or [`BUILD_MENU_BITMAP_FILES`]); each file is
/// scaled with [`scale_file_to_hbitmap`] to `width × height` (source 32×32).
/// Entries whose var is not in `form.menu_items` or whose file cannot be
/// resolved/decoded are skipped (no handle leaks).
pub fn global_menu_bitmap_pairs(
    resources: &Resources,
    form: &NativeForm,
    entries: &[(&str, &str)],
    width: i32,
    height: i32,
) -> Vec<(u32, HBITMAP)> {
    entries
        .iter()
        .filter_map(|&(var, file)| {
            let item_id = *form.menu_items.get(var)?;
            let path = resources.res_file(file)?;
            let bitmap = scale_file_to_hbitmap(&path, width, height)?;
            Some((item_id, bitmap))
        })
        .collect()
}

/// `_GUICTRLMENU_SETITEMBMP($HMENU, $IITEM, $HBITMAP)` (18968–18974) for
/// command-id pairs: fills `MENUITEMINFO` with `fMask = MIIM_BITMAP` and
/// `hbmpItem = bitmap` and calls `SetMenuItemInfoW(menu, command_id,
/// MF_BYCOMMAND, …)` (AutoIt's helper name notwithstanding, this is the
/// item-bitmap field `BmpItem`/`$MIIM_BITMAP`; Win32 `SetMenuItemBitmaps`
/// sets the check-mark bitmaps `MIIM_CHECKMARKS` instead). Item positions are
/// addressed by command id via [`NativeForm::menu_items`]. Null handles are
/// skipped. Returns the number of updated menu items.
pub fn set_menu_item_bitmaps(menu: HMENU, bitmaps: &[(u32, HBITMAP)]) -> usize {
    if menu.is_null() {
        return 0;
    }
    let mut applied = 0;
    for &(item_id, bitmap) in bitmaps {
        if bitmap.is_null() {
            continue;
        }
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_BITMAP;
        info.hbmpItem = bitmap;
        let ok = unsafe {
            SetMenuItemInfoW(menu, item_id, 0 /* MF_BYCOMMAND */, &info)
        };
        if ok != 0 {
            applied += 1;
        }
    }
    applied
}

/// Clear the item bitmaps set by [`set_menu_item_bitmaps`] (`MIIM_BITMAP`
/// with a null `hbmpItem`, so a menu never keeps a pointer to a freed HBITMAP).
pub fn clear_menu_item_bitmaps(menu: HMENU, bitmaps: &[(u32, HBITMAP)]) {
    if menu.is_null() {
        return;
    }
    for &(item_id, bitmap) in bitmaps {
        if !bitmap.is_null() {
            let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
            info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
            info.fMask = MIIM_BITMAP;
            info.hbmpItem = std::ptr::null_mut();
            let _ = unsafe {
                SetMenuItemInfoW(menu, item_id, 0 /* MF_BYCOMMAND */, &info)
            };
        }
    }
}

fn delete_menu_bitmaps(bitmaps: &[(u32, HBITMAP)]) {
    for &(_, bitmap) in bitmaps {
        if !bitmap.is_null() {
            let _ = delete_tracked_bitmap(bitmap);
        }
    }
}

/// RAII cleanup for the `*_with_bitmaps` popup helpers: applies the item
/// bitmaps before `TrackPopupMenu` and, on drop, clears them and deletes the
/// HBITMAPs after the menu closed (including early returns/unwind).
struct MenuBitmapCleanup<'a> {
    menu: HMENU,
    bitmaps: &'a [(u32, HBITMAP)],
}

impl<'a> MenuBitmapCleanup<'a> {
    fn apply(menu: HMENU, bitmaps: &'a [(u32, HBITMAP)]) -> Self {
        set_menu_item_bitmaps(menu, bitmaps);
        Self { menu, bitmaps }
    }
}

impl Drop for MenuBitmapCleanup<'_> {
    fn drop(&mut self) {
        clear_menu_item_bitmaps(self.menu, self.bitmaps);
        delete_menu_bitmaps(self.bitmaps);
    }
}

/// Drop all row-colour state of one ListView control.
fn clear_listview_colors(hwnd: HWND) {
    LISTVIEW_COLORS.with(|colors| {
        colors.borrow_mut().remove(&(hwnd as isize));
    });
}

/// Drop the tooltip registration bookkeeping of one control.
fn clear_tip_tool(hwnd: HWND) {
    TIP_TOOLS.with(|tools| {
        tools.borrow_mut().remove(&(hwnd as isize));
    });
}

/// Re-index stored row colours after `removed` rows were deleted from a
/// ListView (rows at or below a removed index shift up).
fn remove_listview_rows(hwnd: HWND, removed: &[usize]) {
    if removed.is_empty() {
        return;
    }
    LISTVIEW_COLORS.with(|colors| {
        let mut colors = colors.borrow_mut();
        let key = hwnd as isize;
        let Some(state) = colors.get_mut(&key) else {
            return;
        };
        let mut shifted = HashMap::with_capacity(state.rows.len());
        for (&row, &rgb) in &state.rows {
            if removed.contains(&row) {
                continue;
            }
            let before = removed.iter().filter(|&&gone| gone < row).count();
            shifted.insert(row - before, rgb);
        }
        state.rows = shifted;
        if state.rows.is_empty() {
            colors.remove(&key);
        }
    });
}

/// Row colours stay with their rows when a list that sorts itself puts a new
/// row between them.
fn insert_listview_row(hwnd: HWND, row: usize) {
    LISTVIEW_COLORS.with(|colors| {
        if let Some(state) = colors.borrow_mut().get_mut(&(hwnd as isize)) {
            state.rows = std::mem::take(&mut state.rows)
                .into_iter()
                .map(|(index, rgb)| (index + usize::from(index >= row), rgb))
                .collect();
        }
    });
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
        // Delete dynamic control bitmaps after the child controls/window are
        // gone. Static spec bitmaps were never inserted into this map.
        let dynamic: Vec<HBITMAP> = self
            .dynamic_bitmaps
            .borrow_mut()
            .drain()
            .map(|(_, bitmap)| bitmap)
            .collect();
        for bitmap in dynamic {
            if !bitmap.is_null() {
                unsafe {
                    let _ = DeleteObject(bitmap);
                }
                DYNAMIC_IMAGE_COUNT.with(|count| count.set(count.get().saturating_sub(1)));
            }
        }
    }
}

/// `GUICtrlSetFont`: height in pixels at the screen DPI, rounded down as in
/// AutoIt (20 pt is 26 px, 11 pt is 14 px at 96 DPI).
unsafe fn create_font(pt: f32, weight: i32, face: &str) -> HFONT {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dpi = GetDeviceCaps(screen, LOGPIXELSY as i32);
        ReleaseDC(std::ptr::null_mut(), screen);
        let dpi = if dpi <= 0 { 96 } else { dpi };
        let face = wide(face);
        // DEFAULT_CHARSET (1); precision, quality and pitch are the defaults.
        CreateFontW(
            -((pt * dpi as f32 / 72.0) as i32),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            face.as_ptr(),
        )
    }
}

/// `EN_UPDATE` of a cost or maintenance amount (45268-45282): long numbers
/// get a smaller font.
unsafe fn fit_amount_font(input: HWND) {
    if !AMOUNT_INPUTS.with(|inputs| inputs.borrow().contains(&(input as isize))) {
        return;
    }
    let length =
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(input) };
    let slot = match length {
        0..=4 => 2,
        5 => 1,
        _ => 0,
    };
    let font = AMOUNT_FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        if fonts[slot] == 0 {
            let pt = [8.0, 10.0, 12.0][slot];
            fonts[slot] = unsafe { create_font(pt, 800, "Bookman Old Style") } as isize;
        }
        fonts[slot]
    });
    unsafe { SendMessageW(input, WM_SETFONT, font as usize, 1) };
}

/// AutoIt stretches the image of a picture control to the control's size.
/// Returns a resized copy, or `None` when the size already fits (or the
/// control has none, in which case it takes the image's size).
unsafe fn stretched_copy(control: HWND, bitmap: HBITMAP) -> Option<HBITMAP> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CopyImage, LR_CREATEDIBSECTION};
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(control, &mut rect);
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        let mut info: BITMAP = std::mem::zeroed();
        GetObjectW(
            bitmap as HGDIOBJ,
            std::mem::size_of::<BITMAP>() as i32,
            (&raw mut info).cast(),
        );
        if width <= 0 || height <= 0 || (info.bmWidth, info.bmHeight.abs()) == (width, height) {
            return None;
        }
        let copy = CopyImage(bitmap as _, 0, width, height, LR_CREATEDIBSECTION) as HBITMAP;
        (!copy.is_null()).then_some(copy)
    }
}

fn load_image_cached(
    cache: &mut HashMap<String, Option<HBITMAP>>,
    resources: &Resources,
    file: &str,
) -> Option<HBITMAP> {
    if let Some(bitmap) = cache.get(file) {
        return *bitmap;
    }
    let bitmap = resources
        .res_file(file)
        .and_then(|path| load_hbitmap(&path));
    cache.insert(file.to_owned(), bitmap);
    bitmap
}

/// Control IDs are derived from the spec index (creation order) so tests and
/// UI Automation can map a control ID back to the AutoIt instance.
pub const CONTROL_ID_BASE: u32 = 1000;
pub const MENU_ID_BASE: u32 = 20000;

// ---------------------------------------------------------------------------
// Modal input routing / owned-dialog helpers
// ---------------------------------------------------------------------------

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

fn is_keyboard_message(message: u32) -> bool {
    // WM_KEYDOWN .. WM_UNICHAR (0x0100..=0x0109).
    (0x0100..=0x0109).contains(&message)
}

fn is_mouse_message(message: u32) -> bool {
    // WM_MOUSEMOVE .. WM_MOUSEHWHEEL, non-client mouse, hover.
    (0x0200..=0x020E).contains(&message)
        || (0x00A0..=0x00AD).contains(&message)
        || (0x02A0..=0x02A3).contains(&message)
}

/// Turn Alt + left click on a control into [`UiEvent::AltClick`]. The mouse
/// position decides, so disabled controls work too (`GETCURRENTCONTROL`).
fn take_alt_click(message: &MSG) -> bool {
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
fn next_message(message: &mut MSG) -> bool {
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
fn is_real_input() -> bool {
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

    /// Number of dynamically set control bitmaps (`set_image`,
    /// `set_image_path`, `set_image_rgba*`) currently owned by live
    /// `NativeForm`s on this thread, plus runtime-created tracked bitmaps from
    /// [`scale_file_to_hbitmap`] / menu bitmaps. Replaced bitmaps, deleted
    /// tracked bitmaps and dropped forms are removed from the count after
    /// `DeleteObject`.
    pub fn dynamic_image_count() -> usize {
        DYNAMIC_IMAGE_COUNT.with(|count| count.get())
    }

    /// Whether `handle` is currently a tracked runtime bitmap on this thread
    /// (`scale_file_to_hbitmap` / menu bitmap, not a per-control dynamic
    /// bitmap from `NativeForm::set_image*`).
    pub fn is_tracked_bitmap(handle: isize) -> bool {
        TRACKED_BITMAPS.with(|set| set.borrow().contains(&handle))
    }

    /// Dimensions `(width, height)` of a 32bpp top-down DIB `HBITMAP` created
    /// by this runtime (`scale_file_to_hbitmap`, `set_image*`); `None` for
    /// null/non-DIB handles.
    pub fn bitmap_dimensions(handle: isize) -> Option<(i32, i32)> {
        dib_dimensions(handle as HBITMAP)
    }

    /// Read one pixel `[r, g, b, a]` from a 32bpp top-down DIB `HBITMAP`
    /// created by this runtime (e.g. the result of [`scale_file_to_hbitmap`]).
    pub fn bitmap_pixel(handle: isize, x: u32, y: u32) -> Option<[u8; 4]> {
        dib_pixel(handle as HBITMAP, x, y)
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

/// The open 1600x692 editor window, null without one.
pub(crate) fn editor_window() -> HWND {
    let hwnd = EDITOR_WINDOW.with(Cell::get) as HWND;
    if unsafe { IsWindow(hwnd) } == 0 {
        return std::ptr::null_mut();
    }
    hwnd
}

/// `$G_GUI_X` / `$G_GUI_Y`: position of the visible 1600x692 editor window,
/// on which the original centres its dialogs.
pub fn editor_origin() -> Option<(i32, i32)> {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    (unsafe { GetWindowRect(editor_window(), &mut rect) } != 0).then_some((rect.left, rect.top))
}

/// Timer id of [`status`] on `$LBAPPTITLE`.
const STATUS_TIMER: usize = 0x5354;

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
        let options = crate::dialogs::YesNoOptions {
            header,
            text,
            mode: i32::from(flags & 0xF == 4),
            close: close.unwrap_or(0) as i32,
            ..Default::default()
        };
        return match crate::dialogs::yes_no(owner, lang, &resources, &options) {
            crate::dialogs::YesNoResult::Yes => 6,
            crate::dialogs::YesNoResult::No => 7,
            crate::dialogs::YesNoResult::Cancel => 2,
        };
    }
    let options = crate::infomsg_ui::InfoMsgOptions {
        header: header.to_owned(),
        text: text.to_owned(),
        close_ms: close.unwrap_or(0),
        parent: Some(owner),
        ..Default::default()
    };
    crate::dialogs::run_info_msg(owner, &options, &resources);
    1
}

/// `OPENFILENAMEW`/GetOpenFileName not needed for the first ported forms.
pub fn get_open_file_name(_owner: HWND, _filter: &str) -> Option<String> {
    None
}
