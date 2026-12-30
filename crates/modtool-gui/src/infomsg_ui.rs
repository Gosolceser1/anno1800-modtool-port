//! Native info message overlay (`SHOWINFOMSG`, form `F17`) and the progress
//! overlays (`_PROGRESSON` form `F38`, `_PROGRESSONSTART` form `F39`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5).
//! Everything is built with [`crate::native::NativeForm`] — real Win32
//! controls, no AutoIt/.NET/GDI+ helper process, non-blocking.
//!
//! | AutoIt function | Lines | Form | Rust entry points |
//! |---|---|---|---|
//! | `HIDEINFOMSG` | 55398–55404 | F17 | [`InfoOverlay::hide`], [`hide_info_msg`] |
//! | `SHOWINFO` | 55405–55412 | F17 | [`InfoMsgOptions::show_info`] |
//! | `SHOWDEBUGMSG` | 55413–55414 | F17 | [`InfoMsgOptions::show_debug`] |
//! | `SHOWINFOMSG` | 55416–55522 | F17 `$INFODLG` | [`InfoMsg`], [`InfoOverlay`], [`show_info_msg`] |
//! | `_PROGRESSON` | 63160–63186 | F38 `$PROGRESSGUI` | [`ProgressOverlay::open`], [`ProgressKind::Main`] |
//! | `_PROGRESSONSTART` | 63187–63206 | F39 `$PROGRESSGUI` | [`ProgressOverlay::open`], [`ProgressKind::Start`] |
//! | `_PROGRESSSETSTART` | 63207–63216 | F39 | [`ProgressOverlay::set_progress_start`] |
//! | `_PROGRESSSET` | 63217–63236 | F38 | [`ProgressOverlay::set_progress`] |
//! | `_PROGRESSOFF` | 63237–63245 | — | [`ProgressOverlay::close`] |
//! | `CREATEFRAME` / `CREATEWINDOW` | 67733–67739 / 67710–67732 | F17/F38/F39 | frame/header pictures built dynamically |
//! | `_STRINGSIZE` | 37168–37328 | F17 | local [`strings_size`] (`$BOX[2]`/`$BOX[3]`) |
//!
//! # F17 `SHOWINFOMSG` (55416–55522)
//!
//! * Geometry: `$FONT_SIZE = 12` (18 pt when `StringLen($TEXT) < 24`, measured
//!   before the empty-text substitution), `_STRINGSIZE($TEXT, …, 384, 0)`,
//!   window width `max(box_w + 32, 400)`, height `box_h + 80` (+60 when
//!   `$CLOSE = 0 And $FORGET = 0`, −40 and no header block when `$HEADER = ""`).
//!   Window centred on the 1600×692 editor origin (`$G_GUI_X/Y`); the centre
//!   is computed **before** the header-less height cut (55451–55456), so the
//!   header-less window sits 20 px higher than a centred final height — kept.
//!   The window is created with `WS_EX_TOPMOST` (`WinSetOnTop`, 55494).
//! * Empty `$TEXT` shows `"Something went wrong"` (raw literal, 55433).
//! * `$HEADER <> ""` uses `CREATEWINDOW` (8 chrome pictures, top_clear 40 px
//!   high) and a yellow 20 pt weight-600 Bookman header at (16, 4, width−16,
//!   36); `$HEADER = ""` uses `CREATEFRAME` (4 pictures).
//! * Text labels: shadow label at (+2,+2) in `$COLOR`, main label black on a
//!   transparent background (`SS_CENTER`, `$GUI_WS_EX_PARENTDRAG`), font
//!   `$FONT_SIZE` weight **400** (the measured weight 600 only feeds
//!   `_STRINGSIZE`, 55477/55481).
//! * `$CLOSE = 0 And $FORGET = 0` adds the `$_CANCEL` "OK" button at
//!   `(width/2−40, height−40, 80, 24)`; `$COLOR` colours the shadow label,
//!   the OK background and the window background.
//! * Modes: `$CLOSE > 0` auto-hides after `$CLOSE` ms; `$FORGET = 1` leaves
//!   the window open for a later `HIDEINFOMSG`; otherwise the source enters a
//!   modal loop until Esc (`1B`), right-click (`$GUI_EVENT_SECONDARYUP`) or
//!   `$_CANCEL`. Blocking `Sleep($CLOSE)` / `Sleep(100)` are not used; the
//!   non-blocking overlay exposes [`InfoMsg::tick_at`] and
//!   [`InfoMsg::handle_event`].
//! * `$SHIFTED <> 0` suppresses the overlay while Shift is not held (55432).
//! * `WINAPI_SETLAYEREDWINDOWATTRIBUTES($INFODLG, 16711935)` → native
//!   `WS_EX_LAYERED` magenta colour key. `WinSetOnTop(…, 1)` → `WS_EX_TOPMOST`.
//!
//! Deliberate deviations / fixed defects:
//!
//! 1. **`$BOX[2] > 396` debug branch**: the source calls `MsgBox(1, "", "BIG")`
//!    and switches to a read-only right-aligned input. With `_STRINGSIZE`'s
//!    max width of 384 the branch is unreachable (the returned width never
//!    exceeds 384); the port implements the input branch honestly for
//!    completeness but never shows the debug `"BIG"` message box.
//! 2. **`$_CANCEL` default style**: the source creates the OK button with
//!    `$BS_BITMAP` but no bitmap, so Windows painted an empty button. The
//!    port uses `BS_DEFPUSHBUTTON` so the "OK" caption is visible.
//! 3. **Single-word measurement**: `_STRINGSIZE` fails on a word wider than
//!    the limit and returns a zeroed box; [`strings_size`] hard-breaks long
//!    words (same fix as `dialogs.rs`).
//! 4. **`SHOWINFOMSG` is non-blocking**: no `Sleep(100)` after `HIDEINFOMSG`
//!    and no modal `While` loop; other modules can drive [`InfoOverlay`] /
//!    [`InfoMsg`] from their own message pump. `HIDEINFOMSG` destroys the
//!    previous overlay (slot drop).
//! 5. **Existing overlay replacement**: `SHOWINFOMSG` always hides the
//!    previous `$INFODLG` first (55417) — [`InfoOverlay::show`] does that.
//! 6. **Tooltips**: labels/buttons get the source tooltips ("OK"; the main/sub
//!    labels of F38 via `_GUICTRLCREATELABELTIP`). The shadow/main text labels
//!    use `$GUI_WS_EX_PARENTDRAG`; the native runtime only installs its drag
//!    subclass for pictures, so dragging by the label is not active.
//! 7. **Update API**: `SHOWINFOMSG` itself only creates/destroys; the
//!    reusable [`InfoMsg::update_text`] / [`InfoMsg::set_color`] helpers are
//!    port additions (text is written into both labels/input; the shadow text
//!    colour keeps the creation colour because the native runtime has no
//!    per-control text-colour update, while the OK background follows).
//! 8. **Dead oversize branch** as noted above; the input control spec
//!    `F17-I0016` (style 2178, bg `$COL_BACKCOLOR`) is emitted when
//!    `box_w > 396`.
//!
//! # F38 `_PROGRESSON` (63160–63186) / F39 `_PROGRESSONSTART` (63187–63206)
//!
//! * F38: 460×87 layered popup centred on the editor origin, shifted up by
//!   46 px (`(1600−460)/2`, `(692−87)/2 − 46`, `XPOS`/`YPOS` override), owned
//!   by `$PARENT` (default active window); disabled `progress.bmp` picture
//!   (0,0,460,87), `$PROGMAINTEXT` (16,12,428,18, 12 pt bold Bookman, colour
//!   128) and `$PROGSUBTEXT` (16,32,428,14, 9 pt Bookman, colour 128), both
//!   with label tooltips; `WinSetOnTop(…, 1)`.
//! * F39: 430×8 layered popup at `(1600−430)/2`, `(692−8)/2 − 46`, disabled
//!   `progressstart.bmp` picture (0,0,430,8); no labels, no topmost call.
//! * Both disable `$PARENT` (`GUISetState(@SW_DISABLE, $PARENT)`) until
//!   `_PROGRESSOFF` re-enables and re-activates it.
//! * `_PROGRESSSET($PERCENT, …)`: progress bar at x=13, y=60, height 12,
//!   width `$PERCENT*(window_width−26)/100`, remaining background width
//!   `window_width−26−progress`; non-empty main/sub texts update the labels;
//!   returns 0 when no progress window exists.
//! * `_PROGRESSSETSTART($PERCENT)`: bar at x=1, y=1, height 6, width
//!   `$PERCENT*(window_width−2)/100`.
//! * Deliberate deviations:
//!   1. **No GDI+ Graphics object**: the bar is painted with GDI
//!      `FillRect` on the picture control DC using the same ARGB colours
//!      (`−9202600` = `0xFF738F58`, background `0xFF000000 | $COL_BACKCOLOR`).
//!   2. **Percent clamped to 0..=100**: the legacy divided with raw values
//!      and could paint outside the bar.
//!   3. **Start-bar remainder**: `_PROGRESSSETSTART` filled the remainder
//!      with hard-coded `428 − $PROGW` even though the F39 window is 430 px
//!      wide; the port uses `window_width − 2 − progress`.
//!   4. **Singleton guard**: the source keeps a single `$PROGRESSGUI` global
//!      and returns early when it exists; the port exposes [`ProgressOverlay`]
//!      as an owned value (callers keep it in an `Option` and decide whether
//!      to reuse it), avoiding hidden process-wide state.
//!   5. **Double buffering / flicker**: GDI+ drawing in the original did not
//!      invalidate; the port paints once per `set_*` call on the picture DC.
//!   6. `Sleep`/cursor-wait calls are not modelled.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, FillRect, GetDC, GetDeviceCaps,
    GetTextExtentPoint32W, HDC, HGDIOBJ, LOGPIXELSY, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetAsyncKeyState, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetSystemMetrics, GetWindowLongPtrW, HWND_TOPMOST, IsWindow, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow,
    SetWindowPos, WM_SETTEXT, WS_EX_TOPMOST,
};

use crate::form::{ControlSpec, FontSpec, Lang, Rect, WindowSpec};
use crate::form_data_extra::form as extra_form;
use crate::native::{CreateOptions, NativeForm, UiEvent, wide};
use crate::resources::Resources;

/// Form id of F17 (`SHOWINFOMSG`).
pub const INFOMSG_FORM_ID: &str = "F17";
/// Form id of F38 (`_PROGRESSON`).
pub const PROGRESS_FORM_ID: &str = "F38";
/// Form id of F39 (`_PROGRESSONSTART`).
pub const PROGRESS_START_FORM_ID: &str = "F39";

/// `$COL_BACKCOLOR` / `$C_BACKCOLOR` (38611, 38945).
pub const COL_BACK: u32 = 14_340_007;
/// `$COL_YELLOW` (38609).
pub const COL_YELLOW: u32 = 15_843_084;
/// `$COL_GREEN` (38605).
pub const COL_GREEN: u32 = 10_547_360;
/// `$COL_RED` (38603).
pub const COL_RED: u32 = 15_769_760;
/// `$COL_BLUE` (38606).
pub const COL_BLUE: u32 = 12_632_319;
/// `$COL_SHADE01` (38383).
pub const COL_SHADE01: u32 = 13_484_957;

const BOOKMAN: &str = "Bookman Old Style";
const COLOR_KEY: u32 = 0x00FF_00FF;
const DIALOG_BG: u32 = 0x00DA_CF_A7;
const G_GUI_W: i32 = 1600;
const G_GUI_H: i32 = 692;
const VK_ESCAPE: u32 = 0x1B;
const BN_CLICKED: u16 = 0;
/// GDI+ fill colour `-9202600` (`0xFF738F58`).
const PROGRESS_FILL_ARGB: u32 = -9_202_600i32 as u32;

/// Centred 1600×692 editor origin on the primary monitor (`$G_GUI_X/Y`).
pub fn centered_editor_origin() -> (i32, i32) {
    if let Some(origin) = crate::native::editor_origin() {
        return origin;
    }
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((screen_w - G_GUI_W) / 2, (screen_h - G_GUI_H) / 2)
}

/// Whether `WS_EX_TOPMOST` is set on `hwnd`.
pub fn is_window_topmost(hwnd: HWND) -> bool {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return false;
    }
    let exstyle = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    (exstyle & WS_EX_TOPMOST) != 0
}

fn set_topmost(hwnd: HWND, topmost: bool) {
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return;
    }
    let after = if topmost {
        HWND_TOPMOST
    } else {
        windows_sys::Win32::UI::WindowsAndMessaging::HWND_NOTOPMOST
    };
    unsafe {
        SetWindowPos(
            hwnd,
            after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn shift_down() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT as i32) < 0 }
}

fn live_parent(parent: Option<HWND>) -> Option<HWND> {
    parent.filter(|parent| !parent.is_null() && unsafe { IsWindow(*parent) } != 0)
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn spec_by_instance(form_id: &str, instance: &str) -> ControlSpec {
    extra_form(form_id)
        .and_then(|table| {
            table
                .controls
                .iter()
                .find(|spec| spec.instance == instance)
                .copied()
        })
        .unwrap_or_else(|| panic!("{form_id} spec {instance} missing"))
}

fn form_window(form_id: &str) -> WindowSpec {
    extra_form(form_id)
        .map(|table| table.window)
        .unwrap_or_else(|| panic!("{form_id} window missing"))
}

// ---------------------------------------------------------------------------
// `_STRINGSIZE` (37168–37328): width and height
// ---------------------------------------------------------------------------

/// Normalize lone `\r`/`\n` to CRLF (`_STRINGSIZE` 37253).
fn normalize_crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\r\n");
            }
            '\n' => out.push_str("\r\n"),
            other => out.push(other),
        }
    }
    out
}

unsafe fn text_extent(dc: HDC, text: &str) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut size: windows_sys::Win32::Foundation::SIZE = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetTextExtentPoint32W(dc, units.as_ptr(), units.len() as i32, &mut size) };
    if ok == 0 { (0, 0) } else { (size.cx, size.cy) }
}

fn fallback_strings_size(text: &str, size_pt: f32, max_width: i32) -> (i32, i32) {
    let line_height = ((size_pt * 96.0 / 72.0).round() as i32).max(1);
    let char_width = (size_pt * 0.65).max(1.0);
    let normalized = normalize_crlf(text);
    let lines: Vec<&str> = normalized.split("\r\n").collect();
    let measured = lines
        .iter()
        .map(|line| (line.chars().count() as f32 * char_width).ceil() as i32)
        .max()
        .unwrap_or(0);
    if max_width > 0 && measured > max_width {
        let mut count = 0i32;
        for line in &lines {
            let width = (line.chars().count() as f32 * char_width).ceil() as i32;
            count += (width.max(1) + max_width - 1) / max_width;
        }
        return (max_width, count.max(1) * line_height + 4);
    }
    (measured, lines.len() as i32 * line_height + 4)
}

/// Port of `_STRINGSIZE` (`$BOX[2]` width, `$BOX[3]` height; lines
/// 37168–37328). `max_width = 0` measures unwrapped lines; a positive
/// `max_width` wraps long text at spaces and returns the limit as width.
/// Fixed: a single word wider than `max_width` is hard-broken instead of
/// returning a zeroed box.
pub fn strings_size(
    text: &str,
    size_pt: f32,
    weight: u16,
    face: &str,
    max_width: i32,
) -> (i32, i32) {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return fallback_strings_size(text, size_pt, max_width);
        }
        let dpi = {
            let value = GetDeviceCaps(screen, LOGPIXELSY as i32);
            if value <= 0 { 96 } else { value }
        };
        let height = -(((size_pt * dpi as f32) / 72.0).round() as i32);
        let face_wide = wide(face);
        let font = CreateFontW(
            height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            face_wide.as_ptr(),
        );
        if font.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return fallback_strings_size(text, size_pt, max_width);
        }
        let old = SelectObject(screen, font as HGDIOBJ);
        let result = measure_string_size(screen, text, max_width, (-height).max(1));
        SelectObject(screen, old);
        let _ = DeleteObject(font as HGDIOBJ);
        ReleaseDC(std::ptr::null_mut(), screen);
        result
    }
}

unsafe fn measure_string_size(dc: HDC, text: &str, max_width: i32, font_height: i32) -> (i32, i32) {
    let normalized = normalize_crlf(text);
    let mut lines: Vec<String> = normalized.split("\r\n").map(str::to_owned).collect();
    let mut line_height = 0i32;
    let mut line_width = 0i32;
    for line in &lines {
        let (w, h) = unsafe { text_extent(dc, line) };
        line_width = line_width.max(w);
        line_height = line_height.max(h);
    }
    if line_height == 0 {
        line_height = font_height;
    }
    if max_width == 0 || line_width <= max_width {
        return (line_width, lines.len() as i32 * line_height + 4);
    }
    let mut line_count = 0i32;
    for line in &mut lines {
        let (w, _) = unsafe { text_extent(dc, line) };
        if w < max_width - 4 {
            line_count += 1;
            continue;
        }
        let mut rest: Vec<char> = line.chars().collect();
        while !rest.is_empty() {
            let mut last_word = 0usize;
            let mut break_at: Option<usize> = None;
            for i in 1..=rest.len() {
                if rest[i - 1] == ' ' {
                    last_word = i;
                }
                let prefix: String = rest[..i].iter().collect();
                if unsafe { text_extent(dc, &prefix) }.0 >= max_width - 4 {
                    break_at = Some(i);
                    break;
                }
            }
            line_count += 1;
            let Some(_) = break_at else {
                break;
            };
            let keep = if last_word > 0 {
                last_word
            } else {
                // Original `_STRINGSIZE` errors out (no space to wrap at);
                // fixed: hard-break the overlong word.
                let mut take = 1usize;
                for k in 1..=rest.len() {
                    let prefix: String = rest[..k].iter().collect();
                    if unsafe { text_extent(dc, &prefix) }.0 >= max_width - 4 {
                        break;
                    }
                    take = k;
                }
                take
            };
            let next: String = rest[keep..].iter().collect();
            let trimmed = next.trim_start();
            if trimmed.is_empty() {
                break;
            }
            rest = trimmed.chars().collect();
        }
    }
    (max_width, line_count.max(1) * line_height + 4)
}

// ---------------------------------------------------------------------------
// F17 SHOWINFOMSG (55416–55522)
// ---------------------------------------------------------------------------

/// Parameters of one `SHOWINFOMSG` call (55416).
#[derive(Debug, Clone)]
pub struct InfoMsgOptions {
    /// `$HEADER` (raw string; `""` = frameless variant without `top_clear`).
    pub header: String,
    /// `$TEXT`; empty becomes `"Something went wrong"` (55433).
    pub text: String,
    /// `$CLOSE` in milliseconds (`> 0` auto-hides after that time).
    pub close_ms: u32,
    /// `$COLOR` (default `$COL_BACKCOLOR`).
    pub color: u32,
    /// `$FORGET`: return immediately and keep the overlay open
    /// (`HIDEINFOMSG` closes it later); no OK button.
    pub forget: bool,
    /// `$SHIFTED`: only show while Shift is held (55432).
    pub shifted: bool,
    /// `$G_GUI_X/$G_GUI_Y` editor origin; `None` = centred 1600×692 origin.
    pub editor_origin: Option<(i32, i32)>,
    /// Explicit screen position override (tests/repositioning).
    pub position: Option<(i32, i32)>,
    /// `$PARENT` owner window.
    pub parent: Option<HWND>,
}

impl Default for InfoMsgOptions {
    fn default() -> Self {
        Self {
            header: String::new(),
            text: String::new(),
            close_ms: 0,
            color: COL_BACK,
            forget: false,
            shifted: false,
            editor_origin: None,
            position: None,
            parent: None,
        }
    }
}

impl InfoMsgOptions {
    /// `SHOWINFO($TEXT, $DELAY = 500)` (55405–55412): `$FORGET = 1`; a delay
    /// of `-1` becomes `0` with `$FORGET = 0` (modal, waits for OK/Esc).
    pub fn show_info(text: impl Into<String>, delay_ms: i64) -> Self {
        let (close_ms, forget) = if delay_ms < 0 {
            (0, false)
        } else {
            (delay_ms as u32, true)
        };
        Self {
            text: text.into(),
            close_ms,
            forget,
            ..Self::default()
        }
    }

    /// `SHOWDEBUGMSG(...)` (55413–55414): only shown when `debug` is true.
    pub fn show_debug(
        debug: bool,
        header: impl Into<String>,
        text: impl Into<String>,
    ) -> Option<Self> {
        debug.then(|| Self {
            header: header.into(),
            text: text.into(),
            ..Self::default()
        })
    }
}

/// Computed F17 geometry/text model (pure, testable without creating a window).
#[derive(Debug, Clone, PartialEq)]
pub struct InfoMsgLayout {
    /// Effective text (`""` → `"Something went wrong"`).
    pub text: String,
    /// Effective header (`""` → `None`).
    pub header: Option<String>,
    /// Window size.
    pub width: i32,
    pub height: i32,
    /// `$FONT_SIZE` (18 pt for short texts, else 12 pt).
    pub font_pt: f32,
    /// `_STRINGSIZE` result (`$BOX[2]`, `$BOX[3]`).
    pub box_width: i32,
    pub box_height: i32,
    /// `$BOX[2] > 396` input branch (dead in the source; see module docs).
    pub oversize: bool,
    /// `$_CANCEL` OK button exists (`$CLOSE = 0 And $FORGET = 0`).
    pub ok_button: bool,
    /// `$COLOR`.
    pub color: u32,
    /// Text label/input rectangle (16, DY, width−32, box height).
    pub text_rect: Rect,
    /// Colored shadow label at (+2,+2), when `!oversize`.
    pub shadow_rect: Option<Rect>,
    /// Header label rectangle (16, 4, width−16, 36), when header non-empty.
    pub header_rect: Option<Rect>,
    /// OK button rectangle.
    pub ok_rect: Option<Rect>,
    /// Computed screen position for the default editor origin.
    pub default_position: (i32, i32),
}

/// Compute the F17 layout for `options` (`SHOWINFOMSG` 55423–55491).
pub fn layout_info_msg(options: &InfoMsgOptions) -> InfoMsgLayout {
    let text = if options.text.is_empty() {
        "Something went wrong".to_owned()
    } else {
        options.text.clone()
    };
    let header = (!options.header.is_empty()).then(|| options.header.clone());
    let tlen = text.encode_utf16().count();
    let (font_pt, measure_weight) = if tlen < 24 { (18.0, 600) } else { (12.0, 200) };
    let (box_width, box_height) = strings_size(&text, font_pt, measure_weight, BOOKMAN, 384);
    let oversize = box_width > 396;
    let width = (box_width + 32).max(400);
    let mut height = box_height + 80;
    let ok_button = options.close_ms == 0 && !options.forget;
    if ok_button {
        height += 60;
    }
    let origin = options.editor_origin.unwrap_or_else(centered_editor_origin);
    let mut x = origin.0 + (G_GUI_W - width) / 2;
    // Position is computed before `$GUIH -= 40` for the header-less variant
    // (55451–55456), reproduced.
    let mut y = origin.1 + (G_GUI_H - height) / 2;
    if let Some((px, py)) = options.position {
        x = px;
        y = py;
    }
    let dy = if header.is_some() { 56 } else { 20 };
    if header.is_none() {
        height -= 40;
    }
    let header_rect = header.as_ref().map(|_| Rect::new(16, 4, width - 16, 36));
    let text_rect = Rect::new(16, dy, width - 32, box_height);
    let shadow_rect = (!oversize).then(|| Rect::new(18, dy + 2, width - 32, box_height));
    let ok_rect = ok_button.then(|| Rect::new(width / 2 - 40, height - 40, 80, 24));
    InfoMsgLayout {
        text,
        header,
        width,
        height,
        font_pt,
        box_width,
        box_height,
        oversize,
        ok_button,
        color: options.color,
        text_rect,
        shadow_rect,
        header_rect,
        ok_rect,
        default_position: (x, y),
    }
}

fn build_info_specs(layout: &InfoMsgLayout, options: &InfoMsgOptions) -> Vec<ControlSpec> {
    let width = layout.width;
    let height = layout.height;
    let mut specs: Vec<ControlSpec> = Vec::new();
    if layout.header.is_some() {
        // CREATEWINDOW($GUIW, $GUIH) 67713–67720 (F17-I0005..I0012).
        let rects = [
            ("F17-I0005", "top_clear.bmp", Rect::new(0, 0, width, 40)),
            ("F17-I0006", "back_w.bmp", Rect::new(0, 40, 4, height - 40)),
            (
                "F17-I0007",
                "back_e.bmp",
                Rect::new(width - 4, 40, 4, height - 40),
            ),
            (
                "F17-I0008",
                "back_s.bmp",
                Rect::new(0, height - 4, width, 4),
            ),
            (
                "F17-I0009",
                "back_sw.bmp",
                Rect::new(0, height - 16, 16, 16),
            ),
            (
                "F17-I0010",
                "back_se.bmp",
                Rect::new(width - 16, height - 16, 16, 16),
            ),
            ("F17-I0011", "back_nw.bmp", Rect::new(0, 0, 16, 16)),
            ("F17-I0012", "back_ne.bmp", Rect::new(width - 16, 0, 16, 16)),
        ];
        for (instance, image, rect) in rects {
            let mut spec = spec_by_instance(INFOMSG_FORM_ID, instance);
            spec.rect = rect;
            spec.image = image;
            specs.push(spec);
        }
    } else {
        // CREATEFRAME($GUIW, $GUIH) 67735–67738 (F17-I0001..I0004).
        let rects = [
            ("F17-I0001", "back_s.bmp", Rect::new(0, 0, width, 4)),
            ("F17-I0002", "back_w.bmp", Rect::new(0, 0, 4, height)),
            (
                "F17-I0003",
                "back_e.bmp",
                Rect::new(width - 4, 0, 4, height),
            ),
            (
                "F17-I0004",
                "back_s.bmp",
                Rect::new(0, height - 4, width, 4),
            ),
        ];
        for (instance, image, rect) in rects {
            let mut spec = spec_by_instance(INFOMSG_FORM_ID, instance);
            spec.rect = rect;
            spec.image = image;
            specs.push(spec);
        }
    }
    if let Some(header) = &layout.header {
        let mut spec = spec_by_instance(INFOMSG_FORM_ID, "F17-I0013");
        let text = leak(header.clone());
        spec.rect = layout
            .header_rect
            .unwrap_or(Rect::new(16, 4, width - 16, 36));
        spec.text_en = text;
        spec.text_de = text;
        specs.push(spec);
    }
    let text = leak(layout.text.clone());
    let text_font = FontSpec::new(layout.font_pt, 400, BOOKMAN);
    if layout.oversize {
        let mut spec = spec_by_instance(INFOMSG_FORM_ID, "F17-I0016");
        spec.rect = Rect::new(18, layout.text_rect.y + 2, width - 32, layout.box_height);
        spec.text_en = text;
        spec.text_de = text;
        spec.fg = 0;
        spec.bg = COL_BACK as i32;
        specs.push(spec);
    } else {
        let mut shadow = spec_by_instance(INFOMSG_FORM_ID, "F17-I0014");
        shadow.rect =
            layout
                .shadow_rect
                .unwrap_or(Rect::new(18, 22, width - 32, layout.box_height));
        shadow.text_en = text;
        shadow.text_de = text;
        shadow.font = text_font;
        shadow.fg = options.color as i32;
        specs.push(shadow);
        let mut main = spec_by_instance(INFOMSG_FORM_ID, "F17-I0015");
        main.rect = layout.text_rect;
        main.text_en = text;
        main.text_de = text;
        main.font = text_font;
        main.fg = 0;
        main.bg = -2;
        specs.push(main);
    }
    if let Some(ok) = layout.ok_rect {
        let mut button = spec_by_instance(INFOMSG_FORM_ID, "F17-I0017");
        button.rect = ok;
        // Fixed defect: the source passed $BS_BITMAP without a bitmap and the
        // caption was not painted; use BS_DEFPUSHBUTTON so "OK" is visible.
        button.style_value = 1;
        button.bg = options.color as i32;
        specs.push(button);
    }
    specs
}

fn set_instance_text(form: &NativeForm, instance: &str, text: &str) {
    if let Some(hwnd) = form.hwnd_by_instance(instance) {
        let buffer = wide(text);
        unsafe {
            SendMessageW(hwnd, WM_SETTEXT, 0, buffer.as_ptr() as isize);
        }
    }
}

/// A live non-blocking `SHOWINFOMSG` overlay (F17).
pub struct InfoMsg {
    /// The native layered window.
    pub form: NativeForm,
    /// Computed geometry/text model.
    pub layout: InfoMsgLayout,
    /// Effective `$COLOR`.
    pub color: u32,
    /// Creation time used by [`Self::tick_at`].
    pub opened: Instant,
    /// Auto-hide duration (`$CLOSE > 0`).
    pub close_ms: Option<u32>,
    /// `$FORGET`: toast managed by the caller (`HIDEINFOMSG`).
    pub forget: bool,
    parent: HWND,
    closed: bool,
}

impl InfoMsg {
    /// Create and show a `SHOWINFOMSG` overlay (`55416–55522`).
    ///
    /// Returns `Ok(None)` when `options.shifted` is set and Shift is not held
    /// (`55432`). No blocking `Sleep` is performed; `close_ms` is honoured by
    /// [`Self::tick_at`].
    pub fn open(options: &InfoMsgOptions, resources: &Resources) -> Result<Option<Self>, String> {
        if options.shifted && !shift_down() {
            return Ok(None);
        }
        let layout = layout_info_msg(options);
        let specs: &'static [ControlSpec] =
            Box::leak(build_info_specs(&layout, options).into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width: layout.width,
            height: layout.height,
            style: 0x8000_0000, // $WS_POPUP
            // `$WS_EX_LAYERED`; topmost at creation (`WinSetOnTop` 55494) so
            // owned/hidden-parent cases keep the band too.
            exstyle: 0x0008_0000 | WS_EX_TOPMOST,
            color_key: COLOR_KEY,
            background: DIALOG_BG,
            function: "SHOWINFOMSG",
            source_line: 55457,
        };
        let parent = live_parent(options.parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            Lang::English,
            CreateOptions {
                position: Some(layout.default_position),
                owner: parent,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        form.show();
        set_topmost(form.hwnd, true);
        Ok(Some(Self {
            form,
            close_ms: (options.close_ms > 0).then_some(options.close_ms),
            layout,
            color: options.color,
            opened: Instant::now(),
            forget: options.forget,
            parent: parent.unwrap_or(std::ptr::null_mut()),
            closed: false,
        }))
    }

    pub(crate) fn form(&self) -> &NativeForm {
        &self.form
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether the overlay is alive, open and visible.
    pub fn is_visible(&self) -> bool {
        !self.closed && self.form.is_visible()
    }

    /// Whether the overlay was closed by OK/Esc/right-click/Close/tick.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Modal mode (`$CLOSE = 0 And $FORGET = 0`): OK button present and
    /// Esc/right-click/OK close the overlay.
    pub fn is_modal(&self) -> bool {
        self.close_ms.is_none() && !self.forget
    }

    /// Creation `$COLOR`.
    pub fn color(&self) -> u32 {
        self.color
    }

    /// Update the displayed text without resizing (`$TEXT` in the labels or
    /// the oversize input). Empty text uses `"Something went wrong"`.
    pub fn update_text(&mut self, text: &str) {
        if self.closed {
            return;
        }
        let effective = if text.is_empty() {
            "Something went wrong".to_owned()
        } else {
            text.to_owned()
        };
        if self.layout.oversize {
            set_instance_text(&self.form, "F17-I0016", &effective);
        } else {
            set_instance_text(&self.form, "F17-I0014", &effective);
            set_instance_text(&self.form, "F17-I0015", &effective);
        }
        self.layout.text = effective;
    }

    /// Update `$COLOR` (the OK button background follows; the shadow label
    /// text colour keeps its creation colour because the native runtime has
    /// no per-control text-colour update).
    pub fn set_color(&mut self, color: u32) {
        self.color = color;
        self.layout.color = color;
        if self.layout.ok_button {
            self.form.set_bk_color_var("$_CANCEL", Some(color));
        }
    }

    /// Auto-hide check: closes the overlay once `$CLOSE` milliseconds elapsed
    /// since [`Self::opened`]. Returns `true` when the overlay is closed.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        if self.closed {
            return true;
        }
        if let Some(ms) = self.close_ms
            && now.saturating_duration_since(self.opened) >= Duration::from_millis(u64::from(ms))
        {
            self.close();
            return true;
        }
        false
    }

    /// [`Self::tick_at`] with `Instant::now()`.
    pub fn tick(&mut self) -> bool {
        self.tick_at(Instant::now())
    }

    /// Process a UI event directed at the overlay. Returns `true` when the
    /// overlay closed. `WM_CLOSE`/destroy always close; Esc (`1b`),
    /// right-click (`$GUI_EVENT_SECONDARYUP`) and the OK button close in
    /// modal mode (55487–55514).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.closed {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.close();
                true
            }
            UiEvent::ContextMenu { window, .. } if window == hwnd && self.is_modal() => {
                self.close();
                true
            }
            UiEvent::Key { vk, .. } if vk == VK_ESCAPE && self.is_modal() => {
                self.close();
                true
            }
            UiEvent::Command { window, id, code }
                if window == hwnd
                    && self.is_modal()
                    && code == BN_CLICKED
                    && self.form.var_by_control_id(id) == Some("$_CANCEL") =>
            {
                self.close();
                true
            }
            _ => false,
        }
    }

    /// Hide and mark closed (`HIDEINFOMSG` / `_GUIDelete($INFODLG)`). The
    /// native window is destroyed when the value is dropped.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.form.hide();
        self.closed = true;
        if !self.parent.is_null() && unsafe { IsWindow(self.parent) } != 0 {
            unsafe {
                SetForegroundWindow(self.parent);
            }
        }
    }
}

/// `HIDEINFOMSG` (55398–55404): destroy the slot's overlay.
pub fn hide_info_msg(slot: &mut Option<InfoMsg>) {
    if let Some(mut msg) = slot.take() {
        msg.close();
    }
}

/// `SHOWINFOMSG(...)` as a free function: returns `Ok(None)` when suppressed
/// by `$SHIFTED`; the caller owns the returned overlay (non-blocking).
pub fn show_info_msg(
    options: &InfoMsgOptions,
    resources: &Resources,
) -> Result<Option<InfoMsg>, String> {
    InfoMsg::open(options, resources)
}

/// `SHOWINFO($TEXT, $DELAY)` convenience wrapper (55405–55412).
pub fn show_info(
    text: impl Into<String>,
    delay_ms: i64,
    resources: &Resources,
    parent: Option<HWND>,
) -> Result<Option<InfoMsg>, String> {
    let mut options = InfoMsgOptions::show_info(text, delay_ms);
    options.parent = parent;
    show_info_msg(&options, resources)
}

/// Reusable single-slot manager mirroring the global `$INFODLG`: every
/// [`Self::show`] hides the previous overlay first (`HIDEINFOMSG`).
#[derive(Default)]
pub struct InfoOverlay {
    current: Option<InfoMsg>,
}

impl InfoOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether an overlay is currently held (even if auto-hidden; check
    /// [`InfoMsg::is_visible`]).
    pub fn is_open(&self) -> bool {
        self.current.is_some()
    }

    /// The current overlay.
    pub fn current(&self) -> Option<&InfoMsg> {
        self.current.as_ref()
    }

    /// Mutable access to the current overlay (e.g. `update_text`).
    pub fn current_mut(&mut self) -> Option<&mut InfoMsg> {
        self.current.as_mut()
    }

    /// `SHOWINFOMSG`: hide the previous overlay, then open the new one. Returns
    /// `true` when an overlay is shown (`false` when `$SHIFTED` suppressed it).
    pub fn show(
        &mut self,
        options: &InfoMsgOptions,
        resources: &Resources,
    ) -> Result<bool, String> {
        self.hide();
        let msg = InfoMsg::open(options, resources)?;
        let shown = msg.is_some();
        self.current = msg;
        Ok(shown)
    }

    /// `HIDEINFOMSG`.
    pub fn hide(&mut self) {
        hide_info_msg(&mut self.current);
    }

    /// Update the text of the current overlay, when one exists.
    pub fn update_text(&mut self, text: &str) -> bool {
        if let Some(msg) = self.current.as_mut() {
            msg.update_text(text);
            true
        } else {
            false
        }
    }

    /// Update the colour of the current overlay, when one exists.
    pub fn set_color(&mut self, color: u32) -> bool {
        if let Some(msg) = self.current.as_mut() {
            msg.set_color(color);
            true
        } else {
            false
        }
    }

    /// Tick the auto-hide timer; drops an auto-closed overlay. Returns `true`
    /// when this call closed the overlay.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        let Some(msg) = self.current.as_mut() else {
            return false;
        };
        let closed = msg.tick_at(now);
        if closed {
            self.current = None;
        }
        closed
    }

    /// Delegate an event to the current overlay; drops it when it closes.
    /// Returns `true` when this call closed the overlay.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let Some(msg) = self.current.as_mut() else {
            return false;
        };
        let closed = msg.handle_event(event);
        if closed {
            self.current = None;
        }
        closed
    }

    /// Take the current overlay without destroying it immediately.
    pub fn take(&mut self) -> Option<InfoMsg> {
        self.current.take()
    }
}

// ---------------------------------------------------------------------------
// F38 _PROGRESSON / F39 _PROGRESSONSTART (63160–63245)
// ---------------------------------------------------------------------------

/// Which progress window (`_PROGRESSON` F38 vs `_PROGRESSONSTART` F39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressKind {
    /// F38: 460×87 with `progress.bmp`, main/sub labels and topmost.
    Main,
    /// F39: 430×8 startup bar with `progressstart.bmp`.
    Start,
}

impl ProgressKind {
    /// Form id (`F38`/`F39`).
    pub const fn form_id(self) -> &'static str {
        match self {
            ProgressKind::Main => PROGRESS_FORM_ID,
            ProgressKind::Start => PROGRESS_START_FORM_ID,
        }
    }

    /// Window size (`460×87` / `430×8`).
    pub fn size(self) -> (i32, i32) {
        let window = form_window(self.form_id());
        (window.width, window.height)
    }
}

/// Parameters of `_PROGRESSON` / `_PROGRESSONSTART` (63160–63206).
#[derive(Debug, Clone)]
pub struct ProgressOptions {
    pub kind: ProgressKind,
    /// `$MAINTEXT`.
    pub main_text: String,
    /// `$SUBTEXT`.
    pub sub_text: String,
    /// `$PARENT` (disabled while the progress window is open); `None` = no
    /// parent to disable.
    pub parent: Option<HWND>,
    /// Explicit position override (`$XPOS`, `$YPOS`).
    pub position: Option<(i32, i32)>,
    /// `$G_GUI_X/$G_GUI_Y`; `None` = centred 1600×692 origin.
    pub editor_origin: Option<(i32, i32)>,
}

impl ProgressOptions {
    /// F38 options with main and sub text.
    pub fn main(main_text: impl Into<String>, sub_text: impl Into<String>) -> Self {
        Self {
            kind: ProgressKind::Main,
            main_text: main_text.into(),
            sub_text: sub_text.into(),
            parent: None,
            position: None,
            editor_origin: None,
        }
    }

    /// F39 startup progress options (texts are accepted but F39 has no
    /// labels).
    pub fn start(main_text: impl Into<String>, sub_text: impl Into<String>) -> Self {
        Self {
            kind: ProgressKind::Start,
            main_text: main_text.into(),
            sub_text: sub_text.into(),
            parent: None,
            position: None,
            editor_origin: None,
        }
    }
}

fn build_progress_specs(kind: ProgressKind, main_text: &str, sub_text: &str) -> Vec<ControlSpec> {
    let table = extra_form(kind.form_id()).unwrap_or_else(|| panic!("{} missing", kind.form_id()));
    let mut specs: Vec<ControlSpec> = Vec::with_capacity(table.controls.len());
    match kind {
        ProgressKind::Main => {
            for base in table.controls {
                let mut spec = *base;
                match spec.instance {
                    "F38-I0002" => {
                        let text = leak(main_text.to_owned());
                        spec.text_en = text;
                        spec.text_de = text;
                        spec.tooltip_en = text;
                        spec.tooltip_de = text;
                    }
                    "F38-I0003" => {
                        let text = leak(sub_text.to_owned());
                        spec.text_en = text;
                        spec.text_de = text;
                        spec.tooltip_en = text;
                        spec.tooltip_de = text;
                    }
                    _ => {}
                }
                specs.push(spec);
            }
        }
        ProgressKind::Start => {
            for base in table.controls {
                specs.push(*base);
            }
        }
    }
    specs
}

fn argb_to_colorref(argb: u32) -> u32 {
    let r = (argb >> 16) & 0xFF;
    let g = (argb >> 8) & 0xFF;
    let b = argb & 0xFF;
    r | (g << 8) | (b << 16)
}

fn fill_solid_rect(hdc: HDC, rect: (i32, i32, i32, i32), colorref: u32) {
    if rect.2 <= 0 || rect.3 <= 0 {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(colorref);
        if brush.is_null() {
            return;
        }
        let fill = RECT {
            left: rect.0,
            top: rect.1,
            right: rect.0 + rect.2,
            bottom: rect.1 + rect.3,
        };
        FillRect(hdc, &fill, brush);
        let _ = DeleteObject(brush);
    }
}

type ScreenRect = (i32, i32, i32, i32);

/// A live non-blocking `_PROGRESSON` (F38) or `_PROGRESSONSTART` (F39)
/// progress overlay.
pub struct ProgressOverlay {
    /// The native layered window.
    pub form: NativeForm,
    /// F38 (`Main`) or F39 (`Start`).
    pub kind: ProgressKind,
    /// Last percent passed to `_PROGRESSSET`/`_PROGRESSSETSTART`.
    pub percent: i32,
    /// Current main label text (F38).
    pub main_text: String,
    /// Current sub label text (F38).
    pub sub_text: String,
    /// Last painted progress rectangle `(x, y, w, h)` relative to the window.
    pub progress_rect: Option<ScreenRect>,
    /// Last painted background remainder rectangle `(x, y, w, h)`.
    pub back_rect: Option<ScreenRect>,
    parent: HWND,
    parent_disabled: bool,
    closed: bool,
    width: i32,
    height: i32,
}

impl ProgressOverlay {
    /// Create and show a progress window (`_PROGRESSON` 63160–63186 /
    /// `_PROGRESSONSTART` 63187–63206). F38 is topmost; both disable the
    /// parent until [`Self::close`].
    pub fn open(options: &ProgressOptions, resources: &Resources) -> Result<Self, String> {
        let table = extra_form(options.kind.form_id())
            .unwrap_or_else(|| panic!("{} spec missing", options.kind.form_id()));
        let (width, height) = (table.window.width, table.window.height);
        let origin = options.editor_origin.unwrap_or_else(centered_editor_origin);
        let mut x = origin.0 + (G_GUI_W - width) / 2;
        let mut y = origin.1 + (G_GUI_H - height) / 2 - 46;
        if let Some((px, py)) = options.position {
            x = px;
            y = py;
        }
        let specs: &'static [ControlSpec] = Box::leak(
            build_progress_specs(options.kind, &options.main_text, &options.sub_text)
                .into_boxed_slice(),
        );
        let mut window = table.window;
        window.width = width;
        window.height = height;
        window.color_key = COLOR_KEY;
        window.background = DIALOG_BG;
        if options.kind == ProgressKind::Main {
            // `WinSetOnTop($PROGRESSGUI, "", 1)` (63181). Owned windows are
            // created topmost so the band applies even while the owner is
            // hidden/disabled; `SetWindowPos` below keeps the z-order in sync.
            window.exstyle |= WS_EX_TOPMOST;
        }
        let parent = live_parent(options.parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            Lang::English,
            CreateOptions {
                position: Some((x, y)),
                owner: parent,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        form.show();
        if options.kind == ProgressKind::Main {
            // `WinSetOnTop($PROGRESSGUI, "", 1)` (63181) before
            // `GUISetState(@SW_DISABLE, $PARENT)` (63185); F39 has no topmost
            // call.
            set_topmost(form.hwnd, true);
        }
        let mut parent_disabled = false;
        if let Some(parent) = parent {
            unsafe {
                EnableWindow(parent, 0);
            }
            parent_disabled = true;
        }
        Ok(Self {
            form,
            kind: options.kind,
            percent: 0,
            main_text: options.main_text.clone(),
            sub_text: options.sub_text.clone(),
            progress_rect: None,
            back_rect: None,
            parent: parent.unwrap_or(std::ptr::null_mut()),
            parent_disabled,
            closed: false,
            width,
            height,
        })
    }

    /// Window handle.
    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    /// Whether this overlay was closed with [`Self::close`].
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Window size (`460×87` / `430×8`).
    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    /// Whether the progress window is topmost (F38 only).
    pub fn is_topmost(&self) -> bool {
        is_window_topmost(self.form.hwnd)
    }

    /// Update the F38 main/sub labels (non-empty text different from the
    /// current label is written; `$PROGMAINTEXT`/`$PROGSUBTEXT`, 63228–63233).
    /// F39 has no labels and ignores this.
    pub fn set_texts(&mut self, main_text: Option<&str>, sub_text: Option<&str>) {
        if self.closed || self.kind != ProgressKind::Main {
            return;
        }
        if let Some(text) = main_text.filter(|text| !text.is_empty())
            && text != self.main_text
        {
            self.main_text = text.to_owned();
            self.form.set_text("$PROGMAINTEXT", text);
            self.form.update_tip("$PROGMAINTEXT", text);
        }
        if let Some(text) = sub_text.filter(|text| !text.is_empty())
            && text != self.sub_text
        {
            self.sub_text = text.to_owned();
            self.form.set_text("$PROGSUBTEXT", text);
            self.form.update_tip("$PROGSUBTEXT", text);
        }
    }

    fn picture_instance(&self) -> &'static str {
        match self.kind {
            ProgressKind::Main => "F38-I0001",
            ProgressKind::Start => "F39-I0001",
        }
    }

    fn paint_bar(&self) -> (Option<ScreenRect>, Option<ScreenRect>) {
        let Some(picture) = self.form.hwnd_by_instance(self.picture_instance()) else {
            return (None, None);
        };
        let (x, y, height, total) = match self.kind {
            ProgressKind::Main => (13, 60, 12, self.width - 26),
            ProgressKind::Start => (1, 1, 6, self.width - 2),
        };
        let progress = self.percent * total / 100;
        let back = total - progress;
        let progress_rect = (x, y, progress, height);
        let back_rect = (x + progress, y, back, height);
        let back_argb = 0xFF00_0000 | (COL_BACK & 0x00FF_FFFF);
        unsafe {
            let hdc = GetDC(picture);
            if !hdc.is_null() {
                fill_solid_rect(hdc, progress_rect, argb_to_colorref(PROGRESS_FILL_ARGB));
                fill_solid_rect(hdc, back_rect, argb_to_colorref(back_argb));
                ReleaseDC(picture, hdc);
            }
        }
        (Some(progress_rect), Some(back_rect))
    }

    fn apply_percent(
        &mut self,
        percent: i32,
        main_text: Option<&str>,
        sub_text: Option<&str>,
    ) -> bool {
        if self.closed {
            return false;
        }
        // Fixed: clamp to 0..=100 so the bar cannot paint outside its track.
        let percent = percent.clamp(0, 100);
        self.set_texts(main_text, sub_text);
        self.percent = percent;
        let (progress_rect, back_rect) = self.paint_bar();
        self.progress_rect = progress_rect;
        self.back_rect = back_rect;
        true
    }

    /// `_PROGRESSSET($PERCENT, $MAINTEXT, $SUBTEXT)` (63217–63236). Returns
    /// `false` when the overlay is already closed (legacy returned 0).
    pub fn set_progress(&mut self, percent: i32, main_text: &str, sub_text: &str) -> bool {
        self.apply_percent(percent, Some(main_text), Some(sub_text))
    }

    /// `_PROGRESSSETSTART($PERCENT)` (63207–63216), also tolerated on F38.
    pub fn set_progress_start(&mut self, percent: i32) -> bool {
        self.apply_percent(percent, None, None)
    }

    /// Set only the percentage (no text change), using the kind's geometry.
    pub fn set_percent(&mut self, percent: i32) -> bool {
        self.apply_percent(percent, None, None)
    }

    /// `_PROGRESSOFF` (63237–63245): re-enable + activate the parent and hide
    /// the progress window.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.form.hide();
        self.closed = true;
        if self.parent_disabled {
            self.parent_disabled = false;
            if !self.parent.is_null() && unsafe { IsWindow(self.parent) } != 0 {
                unsafe {
                    EnableWindow(self.parent, 1);
                    SetForegroundWindow(self.parent);
                }
            }
        }
    }
}

impl Drop for ProgressOverlay {
    fn drop(&mut self) {
        self.close();
    }
}
