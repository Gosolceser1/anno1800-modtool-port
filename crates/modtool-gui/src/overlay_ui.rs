//! Native Win32 ports of the ModTool transition/splash/wait overlays and the
//! desaturation helper.
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` (ModTool 5.5,
//! SHA-256 `0D2723C6…EF22F716`). Everything here is built with the generic
//! [`crate::native::NativeForm`] runtime — pure Rust, real Win32 controls, no
//! AutoIt/.NET/GDI+ helper or external process.
//!
//! | AutoIt function | Lines | Form | Rust entry points |
//! |---|---|---|---|
//! | `TITLESPLASH` | 43308–43317 | F05 `$TITLEGUI` (748×590 layered popup) | [`TitlesSplash`] |
//! | `SHOWWAITSPLASH` | 52886–52907 | F12 `$FORMWAIT` (460×87 layered popup) | [`WaitSplash`] / [`WaitSplashKind::ShowWaitSplash`] |
//! | `SHOWWAITSPLASH2` | 52908–52930 | F13 `$FORMWAIT` (443×80 layered popup) | [`WaitSplash`] / [`WaitSplashKind::ShowWaitSplash2`] |
//! | `HIDEWAITSPLASH` | 52931–52935 | — (destroys `$FORMWAIT`) | [`hide_wait_splash`] / [`WaitSplash::close`] |
//! | `DISPLAYWINDOW` | 65929–65986 | F45 `$EMPTYGUI` (1600×692 layered popup) | [`TransitionOverlay`] |
//! | `SHOWEMPTYGUI` | 65987–65993 | F45 | [`show_empty_gui`] |
//! | `SHOWSCREENSHOTGUI` | 65994–65999 | F45 | [`show_screenshot_gui`] |
//! | `HIDEEMPTYGUI` | 66000–66028 | F45 (destroys `$EMPTYGUI`) | [`hide_empty_gui`] |
//! | `DESATURATEGUI_ON` / `_OFF` | 74559–74581 / 74541–74558 | — (parent disable + client-area HSL saturation overlay) | [`Desaturation`], [`desaturate_rgba`], [`desaturation_step_schedule`], [`capture_window_client`] |
//!
//! Shared helpers from the same source: `CREATEBACKGROUND` 67740–67783 (BARE=3
//! branch used by `DISPLAYWINDOW`), `CREATEDEFBUTTONS` 65812–65909,
//! `_GUICTRLCREATEBUTTONTIP` 65910–65916, `_GUICTRLCREATELABELTIP`
//! 65917–65922, `GETPARENTGUI` 63258–63260 and the globals `$G_GUI_W/H`
//! (55252–55253), `$COL_BACKCOLOR` (38611), `$COL_YELLOW` (38609),
//! `$COL_BACK_DARK` (38602), `$G_LANG_SUFFIX` (38953), `$G_FLICKER` (38417),
//! `$G_DESATURATE_VALUE` (38341, default 0 at 55134), `$G_LVFONT` (38671).
//!
//! # Behaviour
//!
//! None of these helpers blocks in the AutoIt source: `TITLESPLASH`,
//! `DISPLAYWINDOW`, `SHOWWAITSPLASH` and `SHOWWAITSPLASH2` create + show the
//! window and return immediately; `HIDEWAITSPLASH`/`HIDEEMPTYGUI` delete it.
//! The Rust API mirrors that: `open(...)` creates and shows the native window
//! (non-blocking), `close(self)` / [`hide_wait_splash`] / [`hide_empty_gui`]
//! destroy it. Nothing here sleeps.
//!
//! * **F05 `TITLESPLASH($BK = "bigback3.bmp")`** — 748×590 layered popup at
//!   `$G_GUI_X + (1600-748)/2, $G_GUI_Y + (692-590)/2` (identical to centring
//!   on a centred 1600×692 editor), one `Pic` `$BACKPIC` (0,0,748,590) with
//!   `$BK` (`bigback3.bmp` normally, `bigback4.bmp` while `source_xml/assets.xml`
//!   is missing — `INILOAD` 55390–55395). The source also creates an animated
//!   `_GUICtrlCreateGif($APPRES & "wheel.gif", "", 298, 425)` (`$HGIF01`,
//!   43312) before `$BACKPIC` (43313–43314). [`TitlesSplash::open`] decodes the
//!   shipped `res/wheel.gif` (151×137, 9 frames, 20 ms each, endless
//!   `NETSCAPE2.0` loop) with the pure-Rust [`crate::gif`] decoder, then
//!   dynamically creates the real `$HGIF01` `STATIC` child at logical
//!   (298,425) sized to the GIF, with the style observed in the original
//!   dump (`_research/original-run/restart/r10-title-splash-controls.txt`,
//!   1.5× DPI: physical 447,637,227,206 → logical 298,425,151,137,
//!   `style=0x5002010E`, `ex=0x0`, `id=3`, above `$BACKPIC`). Every frame is
//!   alpha-composited over the matching crop of `$BK` (transparent GIF pixels
//!   show the splash background) and installed as a 32bpp DIB with
//!   `STM_SETIMAGE`; a `SetTimer`/`TimerProc` callback advances frames using
//!   the per-frame delays (minimum 20 ms like AutoIt 37776–37777) and the GIF
//!   loop count (the shipped wheel loops forever). Tests/callers can drive
//!   playback deterministically with [`TitlesSplash::advance_wheel`] /
//!   [`TitlesSplash::tick`] / [`TitlesSplash::paint_wheel_frame`]. The runtime
//!   form therefore has **2** controls (`$HGIF01` + `$BACKPIC`), matching the
//!   live original dump; the generated F05 table still carries the historical
//!   `SkippedInstance` row for `F05-I0001` (the runtime builds the control
//!   dynamically, like AutoIt's `_GUICtrlCreateGif`). If `wheel.gif` is
//!   missing, corrupt or its control cannot be created, no wheel window is
//!   shown: [`TitlesSplash::gif_error`] gives the reason and
//!   [`TitlesSplash::gif_skipped`] falls back to the F05 table's skipped row
//!   (otherwise it is empty).
//!
//! * **F12 `SHOWWAITSPLASH($PARENT, $SCREEN = "wait1")`** — 460×87 layered
//!   popup at `$G_GUI_X + (1600-460)/2, $G_GUI_Y + (692-87)/2 - 46 + 120`
//!   (= editor origin + (570, 376)), owned by `$PARENT`, `WinSetOnTop(…, 1)`,
//!   disabled picture `$HPIC` (`<screen>_<lang>.jpg`, fallback
//!   `<screen>_eng.jpg`), three transparent labels `$ISTATUS` (100,62,260,20
//!   `SS_CENTER|SS_CENTERIMAGE`), `$ISTATUS_L` (20,62,160,20
//!   `SS_LEFT|SS_CENTERIMAGE`) and `$ISTATUS_R` (360,62,80,20
//!   `SS_RIGHT|SS_CENTERIMAGE`) with white text (`GUICtrlSetDefColor(16777215)`)
//!   on the default background brush `9462817`.
//!
//! * **F13 `SHOWWAITSPLASH2($PARENT, $SCREEN = "wait1")`** — 443×80 layered
//!   popup at editor origin + (578, 306), owned by `$PARENT`; the picture is
//!   created at (-8,-10,460,92) (bleeding 8/10 px past the window, clipped);
//!   the three labels are identical to F12; the source deliberately does
//!   **not** call `WinSetOnTop` for F13 (52914–52929) — kept.
//!
//! * **`HIDEWAITSPLASH($PARENT)`** — `_GUIDelete($FORMWAIT); $FORMWAIT = 0`.
//!   [`WaitSplash::show`] mirrors the `If $FORMWAIT <> 0 Then Return` guard
//!   (52887/52909) with a process-wide slot; [`WaitSplash::open`] is the
//!   unconditional constructor used by tests/callers that manage their own
//!   instance. Status text updates mirror the callers' `GUICtrlSetData($ISTATUS…)`
//!   (`_STARTUP` 42993–43022, `CREATELANGUAGE` 44440, `PICKUPMODS` 47813–47816,
//!   `SCANOBJECTIO` 48091–48094): [`WaitSplash::set_status`],
//!   [`WaitSplash::set_left`], [`WaitSplash::set_right`] and
//!   [`WaitSplash::set_progress`] (`$ARR[2] & "/" & $ARR[3]`, 43013).
//!
//! * **F45 `DISPLAYWINDOW($SHADE = 1)`** — 1600×692 layered popup at the editor
//!   origin (`$G_GUI_X,$G_GUI_Y`): `CREATEBACKGROUND(1600,692,3)` (11 controls:
//!   6 frame/top pictures, the BARE=3 Help/Minimize/Finder/History buttons and
//!   the author label), one `$EMPTYBACK` picture chosen by `$APPMODE`
//!   (`empty_product.jpg`, `empty_farm.jpg`, `empty_factory.jpg`,
//!   `empty_item.jpg`, `empty_vehicle.jpg`, `empty_public.jpg`, fallback
//!   `empty_back.jpg`; lines 65941–65954), `top_clear.bmp` (0,0,1300,40) and
//!   the yellow 20 pt bold `Loading...` label (16,4,1492,36), then
//!   `CREATEBACKGROUND`'s `GUISetFont(10, normal, 0, $G_LVFONT)` plus
//!   `CREATEDEFBUTTONS(1600,692)` (22 controls + 2 context menus / 17 items).
//!   The 7 `$EMPTYBACK` inventory rows are the 7 mutually exclusive branches:
//!   one is created at runtime, so the runtime form has **36** controls
//!   (42 inventory rows − 6 unselected branch variants) + the 19 menu rows =
//!   55 of the 61 inventory instances (the other 6 are the unselected
//!   branches).
//!
//! * **`SHOWEMPTYGUI($SHADE = 1)`** — `If $EMPTYGUI Then Return`; with
//!   `$SHADE = 1` calls `DESATURATEGUI_ON(GETPARENTGUI(), -50, -25)`; shows
//!   `DISPLAYWINDOW`; `WinSetOnTop($EMPTYGUI, "", 1)`; `CURSORWAIT(1, …)`.
//!   [`show_empty_gui`] keeps the singleton guard via an `Option` slot,
//!   topmost is set, and when `$SHADE = 1` **and** `$G_DESATURATE_VALUE <> 0`
//!   the parent is disabled and its captured client area is desaturated in a
//!   child overlay via [`Desaturation`] (the default INI value is 0, so the
//!   original is a no-op by default); `CURSORWAIT` (busy cursor) is not
//!   modelled.
//!
//! * **`SHOWSCREENSHOTGUI($SHADE = 1, $HBITMAP = 0)`** — the source only
//!   implements `If $G_FLICKER = 0 Then SHOWEMPTYGUI($SHADE)`; the flicker
//!   branch is empty and `$G_FLICKER` defaults to 0. [`show_screenshot_gui`]
//!   follows that (`flicker != 0` → no-op, documented).
//!
//! * **`HIDEEMPTYGUI($SHADE = 0)`** — `DESATURATEGUI_OFF(GETPARENTGUI())`,
//!   optional 15-step GDI+ fill-rect animation, `CURSORWAIT(0, …)`,
//!   `_GUIDelete($EMPTYGUI)`. [`hide_empty_gui`] destroys the desaturation
//!   overlay, re-enables the parent and destroys the window immediately; the
//!   GDI+ animation and busy cursor are not reproduced (documented
//!   approximation).
//!
//! * **`DESATURATEGUI_ON($PARENT, $SATURATION, $STEP = -20)` / `_OFF`** —
//!   74559–74581 / 74541–74558. The original stores `$G_DESATURATEGUI =
//!   $PARENT`, disables the parent, captures the parent window
//!   (`_SCREENCAPTURE_CAPTURE`, after `Sleep(200)`), and then for
//!   `$S = 0 To $SATURATION Step $STEP` applies GDI+
//!   `HueSaturationLightness(0, $S, 0)` cumulatively to the captured bitmap
//!   and draws it back onto the parent (`Graphics.DrawImageRect`). `_OFF`
//!   draws the saved `$DESAT_RESTORE` bitmap when `$RESTORE = 1`, re-enables
//!   and activates the parent, and clears `$G_DESATURATEGUI`/`$DESAT_RESTORE`.
//!   The port paints the real effect:
//!   * **Colour math.** GDI+ `HueSaturationLightness` works in HSL: the
//!     saturation parameter multiplies HSL saturation by `k = 1 + S/100`
//!     (clamped to `0..=1`), leaving hue and HSL lightness unchanged.
//!     `S = -100` yields `(max+min)/2` gray, `S = -50` halves HSL
//!     saturation, `S = 0` is the identity. This was probed against the real
//!     `gdiplus.dll` (`red (255,0,0)` at -50 → `(190,64,64)`, at -100 →
//!     `(127,127,127)`; `(200,100,50)` at -50 → `(162,112,88)`).
//!     [`desaturate_rgba`] is the pure single-pass effect (clean float HSL,
//!     round-to-nearest: saturated samples agree with GDI+ within 1–3 levels
//!     and `S = 0` is an exact identity, unlike GDI+'s ±1–3 rounding drift;
//!     saturation outside `-100..=100` is clamped). [`saturation_factor`]
//!     exposes `k`. [`desaturation_step_schedule`] mirrors AutoIt's `For`
//!     loop (`-50, -25` → `0, -25, -50`; default step `-20` with `-50` →
//!     `0, -20, -40`; a positive saturation with the default negative step
//!     yields no iterations, like the `For` loop). [`desaturate_rgba_steps`]
//!     applies the scheduled passes in order (each pass quantizes like
//!     `BitmapApplyEffect` on a 32bpp bitmap); its final frame is what the
//!     overlay shows.
//!   * **Painting.** On [`Desaturation::on`] the parent is disabled, its
//!     **client area** is captured ([`capture_window_client`]:
//!     `PrintWindow(PW_CLIENTONLY|PW_RENDERFULLCONTENT)` → fallback
//!     `WM_PRINTCLIENT` → fallback client-DC `BitBlt` → fallback desktop
//!     `BitBlt` at the client origin; all-black frames are rejected so a
//!     blank/offscreen/minimized parent never receives a black overlay), the
//!     desaturated frame is stored in a 32bpp DIB and shown in a
//!     non-focusable child `STATIC` (`SS_BITMAP`) of the parent covering
//!     `(0,0,client_w,client_h)` at the top of the sibling z-order. As a
//!     child of the parent it stays below owned dialogs (the dialog that
//!     requested the shading remains crisp on top), follows parent moves and
//!     is clipped to the client area. `off()`/`Drop` destroys the overlay
//!     child, deletes the DIB, re-enables the parent and (outside
//!     `MODTOOL_OFFSCREEN_UI`) foregrounds it. If capture or overlay creation
//!     fails the guard semantics stay intact: `painted() == false`,
//!     `overlay_hwnd() == None`, `last_error()` gives the reason, and no
//!     window is shown.
//!   * **Single active effect.** `$G_DESATURATEGUI <> 0 → Return 0` is kept
//!     with a process-wide slot: a second [`Desaturation::on`] while one is
//!     active returns `None` without touching its parent. The guard releases
//!     only its own parent (fixed legacy quirk: AutoIt `_OFF` ignored its
//!     `$PARENT` argument and restored `$G_DESATURATEGUI`, so a nested
//!     dialog's `_OFF` could end the outer effect). `$G_SET_NO_DESAT` remains
//!     caller-side exactly as in the AutoIt call sites.
//!   * **Not reproduced.** The per-step animation frames (only the final
//!     cumulative frame is painted), the `Sleep(200)` before capture, and
//!     `_OFF`'s restore-bitmap redraw / tag-rect invalidate (the untouched
//!     parent is simply revealed when the overlay child is destroyed).
//!     Moving the parent moves the overlay child; resizing it while active
//!     does not recapture/scale the bitmap.
//!
//! # Fixed defects / deliberate deviations
//!
//! 1. **`DISPLAYWINDOW` picture rectangle (65942–65954)** — every branch passes
//!    `$G_GUI_W + -58, $G_GUI_W + -46` as width/height (1542×1554, using the
//!    *width* constant for the height) and `4,40` as position, so the 700×315
//!    bitmap would sit far outside the visible window; the actual visible
//!    image is drawn by GDI+ at `(0, 40, $G_GUI_W - 152, $G_GUI_H - 40)` =
//!    **1448×652** (65983). The port creates the native `$EMPTYBACK` picture at
//!    that visible GDI+ rect and scales the bitmap to 1448×652 with the pure
//!    Rust `image` crate before `STM_SETIMAGE` (same bytes as the GDI+ draw).
//!    The control keeps `SS_BITMAP|SS_CENTERIMAGE`; the picture is centred in
//!    the icon bar area like the source.
//! 2. **`DISPLAYWINDOW` `top_clear.bmp` is created twice** — once by
//!    `CREATEBACKGROUND(…, 3)` (67746) and again at 65955; both are kept 1:1
//!    (same z-order: the second covers the first, author label included as in
//!    the original).
//! 3. **`Loading...` label and `GUISetFont`** — the 20 pt / 800 Bookman
//!    yellow label is created before `GUISetFont(10, …)`; the def-button font
//!    is therefore 10 pt Bookman for the non-overridden buttons and the
//!    original per-button overrides (10/800 titles, 11/800 MOD Creator) are
//!    taken from the F45 table.
//! 4. **Unselected `$EMPTYBACK` branches** — the generated F45 table contains
//!    all seven branch pictures; [`display_window_controls`] keeps only the
//!    one matching [`OverlayAppMode`]. `OverlayAppMode::from_editor_kind`
//!    maps Docklands/Research/WorldMap to the `empty_back.jpg` fallback
//!    because the source switch (65940–65953) has no branch for them.
//! 5. **Animation / GDI+ effects** — `HIDEEMPTYGUI`'s fill animation and the
//!    per-step animation frames of `DESATURATEGUI_ON` are not drawn
//!    (`Desaturation` paints the final cumulative desaturated frame in a
//!    child overlay). With `$G_DESATURATE_VALUE = 0` (the default)
//!    `DESATURATEGUI_ON` is the same no-op as the original. F05 `wheel.gif`
//!    **is** decoded and animated (see below).
//! 6. **F05 wheel GIF playback** — the original `_GUICtrlCreateGif` decodes
//!    with GDI+, builds an `ImageList` of 32bpp frames, and runs a private
//!    asm/thread loop that `Sleep`s each frame delay and draws with
//!    `ImageList_DrawEx` (forever; the loop extension is ignored). The port
//!    uses the pure-Rust [`crate::gif`] decoder (GIF87a/89a, GCT/LCT, GCE
//!    delay/disposal/transparency, interlace, LZW, NETSCAPE loop count,
//!    full-canvas RGBA compositing) and paints opaque frames composited over
//!    the `$BK` crop at (298,425) through `STM_SETIMAGE` (transparent GIF
//!    pixels show the real background instead of GDI+'s opaque ARGB black
//!    matte). Per-frame delays are the GCE centiseconds × 10 ms, clamped to
//!    the original 20 ms minimum; the GIF loop count is honored (no
//!    extension = one pass holding the last frame, `0` = endless, `n` = `n`
//!    extra repetitions) instead of always looping. Playback is driven by a
//!    UI-thread `SetTimer` callback (only fires while that thread pumps
//!    messages) plus explicit [`TitlesSplash::tick`] /
//!    [`TitlesSplash::advance_wheel`] stepping; no background thread, no
//!    `Sleep`. Disposal method 2 clears to transparent (not the logical
//!    screen background colour); reserved disposal values 4–7 are treated as
//!    "none"; frames whose GIF rectangle leaves the logical screen are
//!    rejected. Missing/corrupt `wheel.gif` leaves `$BACKPIC` only and
//!    reports the error through [`TitlesSplash::gif_error`] with the F05
//!    skipped inventory row as [`TitlesSplash::gif_skipped`] fallback.
//! 7. **`TITLESPLASH`/`DISPLAYWINDOW` position** — AutoIt uses
//!    `$G_GUI_X/$G_GUI_Y`; the port accepts an explicit editor origin
//!    (`position: Some((x, y))`) and otherwise computes the same origin the
//!    native editors use (1600×692 centred on the primary monitor).
//! 8. **`WaitSplash`/`TransitionOverlay` destruction** — `NativeForm::close()`
//!    only posts `WM_CLOSE` (the app dispatches it); these overlay helpers are
//!    not part of an editor dispatch loop, so `close(self)` destroys the
//!    window directly with `DestroyWindow` inside `Drop` (like AutoIt's
//!    `GUIDelete`).
//! 9. **`DESATURATEGUI` capture details** — the source captures the whole
//!    parent window (`WinGetPos` rect) and draws it at client `(0,0)`; the
//!    port captures and covers the **client area** only (no non-client/title
//!    bar dimming and the original's non-client offset misalignment is
//!    avoided). `PrintWindow` is declared with a direct `#[link(name =
//!    "user32")] extern` because `windows-sys` only exposes it with the
//!    `Win32_Storage_Xps` feature; the other capture calls use the existing
//!    `Win32_Graphics_Gdi` / `Win32_UI_WindowsAndMessaging` features. Capture
//!    resolution is in physical pixels of the current DPI (no per-monitor DPI
//!    remapping).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use image::RgbaImage;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HGDIOBJ,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::SS_BITMAP;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClientRect, GetSystemMetrics, HMENU, HWND_TOP, IMAGE_BITMAP,
    IsWindow, IsWindowVisible, KillTimer, PRF_CHILDREN, PRF_CLIENT, PRF_ERASEBKGND,
    PW_RENDERFULLCONTENT, SM_CXSCREEN, SM_CYSCREEN, STM_SETIMAGE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, WM_PRINTCLIENT, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

#[link(name = "user32")]
unsafe extern "system" {
    /// `PrintWindow` (user32). Declared directly because windows-sys exposes it
    /// only through its `Win32_Storage_Xps` feature.
    fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> i32;
}

use crate::app::EditorKind;
use crate::form::{ControlSpec, Kind, Lang, Rect};
use crate::form_data_extra::{self, ExtraFormSpec, SkippedInstance};
use crate::gif::{GifFrame, GifImage, decode_gif_file};
use crate::native::{CreateOptions, NativeForm};
use crate::resources::Resources;

/// Inventory id of `DISPLAYWINDOW` (F45).
pub const DISPLAYWINDOW_FORM_ID: &str = "F45";
/// Inventory id of `TITLESPLASH` (F05).
pub const TITLESPLASH_FORM_ID: &str = "F05";
/// Inventory id of `SHOWWAITSPLASH` (F12).
pub const SHOWWAITSPLASH_FORM_ID: &str = "F12";
/// Inventory id of `SHOWWAITSPLASH2` (F13).
pub const SHOWWAITSPLASH2_FORM_ID: &str = "F13";

/// `$G_GUI_W` (55252).
pub const G_GUI_W: i32 = 1600;
/// `$G_GUI_H` (55253).
pub const G_GUI_H: i32 = 692;

/// `$COL_BACKCOLOR` (38611) / `$C_BACKCOLOR` (38945).
pub const COL_BACKCOLOR: i32 = 14_340_007;
/// `$COL_YELLOW` (38609).
pub const COL_YELLOW: i32 = 15_843_084;
/// `$COL_BACK_DARK` (38602).
pub const COL_BACK_DARK: i32 = 5_712_735;
/// `GUICtrlSetDefBkColor(9462817)` in `SHOWWAITSPLASH(2)` (52892/52916).
pub const WAIT_DEF_BKCOLOR: i32 = 9_462_817;
/// `GUICtrlSetDefColor(16777215)` in `SHOWWAITSPLASH(2)` (52893/52917).
pub const WAIT_DEF_FGCOLOR: i32 = 16_777_215;
/// `GUISetState` layered colour key `16711935` (`0x00FF00FF`).
pub const MAGENTA_COLOR_KEY: u32 = 0x00FF_00FF;

/// `$BK` default of `TITLESPLASH` (43308) and `INILOAD` 55394.
pub const TITLE_DEFAULT_BACKGROUND: &str = "bigback3.bmp";
/// `TITLESPLASH("bigback4.bmp")` while `source_xml/assets.xml` is missing
/// (`INILOAD` 55390–55392).
pub const TITLE_EXTRACT_BACKGROUND: &str = "bigback4.bmp";
/// Animated GIF of `TITLESPLASH` (43312).
pub const TITLE_WHEEL_GIF: &str = "wheel.gif";
/// Position of the `$HGIF01` animated wheel control (43312), logical pixels.
pub const TITLE_WHEEL_POS: (i32, i32) = (298, 425);
/// Style of `$HGIF01` observed in the original title-splash dump
/// (`r10-title-splash-controls.txt`: `style=0x5002010E ex=0x0 id=3`):
/// `WS_CHILD | WS_VISIBLE | WS_GROUP | SS_NOTIFY | SS_BITMAP`.
pub const TITLE_WHEEL_STYLE: u32 = 0x5002_010E;
/// Control id of `$HGIF01` in the original dump (wheel = 3, `$BACKPIC` = 4).
pub const TITLE_WHEEL_CONTROL_ID: u32 = 3;
/// Minimum frame delay honored by the original playback thread
/// (`_GIF_CREATE_PGIF` 37776–37777: `If $IDELAY < 20 Then $IDELAY = 20`).
pub const TITLE_WHEEL_MIN_DELAY_MS: u32 = 20;
/// Upper bound for the wheel timer interval; frame timing still accumulates
/// the full per-frame delays.
const TITLE_WHEEL_MAX_TIMER_MS: u32 = 1000;

/// `$SCREEN` default of `SHOWWAITSPLASH(2)` (52886/52908).
pub const WAIT_DEFAULT_SCREEN: &str = "wait1";

/// Visible GDI+ draw rectangle of the `$EMPTYBACK` picture:
/// `_GDIPLUS_GRAPHICSDRAWIMAGERECT($HGRAPHICS, $HIMAGE, 0, 40,
/// ($G_GUI_W + -152), ($G_GUI_H + -40))` (65983).
pub const EMPTY_BACK_DRAW_RECT: Rect = Rect::new(0, 40, 1448, 652);

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn form_spec(id: &str) -> &'static ExtraFormSpec {
    form_data_extra::form(id).unwrap_or_else(|| panic!("{id} missing from form_data_extra"))
}

fn leak_str(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

/// Primary-monitor origin of a centred 1600×692 editor — the port's default
/// for `$G_GUI_X, $G_GUI_Y` when the INI has no explicit position.
pub fn centered_editor_origin() -> (i32, i32) {
    if let Some(origin) = crate::native::editor_origin() {
        return origin;
    }
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((screen_w - G_GUI_W) / 2, (screen_h - G_GUI_H) / 2)
}

/// Scale `file` from `res/` to `width × height` and set it as the bitmap of
/// the `STATIC` control `hwnd` (`STM_SETIMAGE`); the returned `HBITMAP` is
/// owned by the caller (deleted after the window is destroyed).
fn set_scaled_bitmap(
    hwnd: HWND,
    resources: &Resources,
    file: &str,
    width: i32,
    height: i32,
) -> Option<HBITMAP> {
    if width <= 0 || height <= 0 || width > 8192 || height > 8192 {
        return None;
    }
    let path = resources.res_file(file)?;
    let decoded = image::ImageReader::open(&path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .to_rgba8();
    if decoded.width() == 0 || decoded.height() == 0 {
        return None;
    }
    let resized = image::imageops::resize(
        &decoded,
        width as u32,
        height as u32,
        image::imageops::FilterType::Triangle,
    );
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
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
        for (index, pixel) in resized.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        SendMessageW(hwnd, STM_SETIMAGE, 0, bitmap as isize);
        Some(bitmap)
    }
}

// ---------------------------------------------------------------------------
// F45 DISPLAYWINDOW / SHOWEMPTYGUI / HIDEEMPTYGUI / SHOWSCREENSHOTGUI
// ---------------------------------------------------------------------------

/// `$APPMODE` branches of `DISPLAYWINDOW` (65940–65953) plus the
/// `empty_back.jpg` fallback (65954).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverlayAppMode {
    Product,
    Farm,
    Factory,
    Item,
    Vehicle,
    Public,
    /// Any other mode (Docklands, Research, World Map, …) → `empty_back.jpg`.
    Other,
}

impl OverlayAppMode {
    /// All seven modes in inventory/branch order.
    pub const ALL: [OverlayAppMode; 7] = [
        OverlayAppMode::Product,
        OverlayAppMode::Farm,
        OverlayAppMode::Factory,
        OverlayAppMode::Item,
        OverlayAppMode::Vehicle,
        OverlayAppMode::Public,
        OverlayAppMode::Other,
    ];

    /// Index into [`OverlayAppMode::ALL`].
    pub const fn index(self) -> usize {
        match self {
            OverlayAppMode::Product => 0,
            OverlayAppMode::Farm => 1,
            OverlayAppMode::Factory => 2,
            OverlayAppMode::Item => 3,
            OverlayAppMode::Vehicle => 4,
            OverlayAppMode::Public => 5,
            OverlayAppMode::Other => 6,
        }
    }

    /// `$EMPTYBACK` picture file of this branch (65942–65954).
    pub const fn image_name(self) -> &'static str {
        match self {
            OverlayAppMode::Product => "empty_product.jpg",
            OverlayAppMode::Farm => "empty_farm.jpg",
            OverlayAppMode::Factory => "empty_factory.jpg",
            OverlayAppMode::Item => "empty_item.jpg",
            OverlayAppMode::Vehicle => "empty_vehicle.jpg",
            OverlayAppMode::Public => "empty_public.jpg",
            OverlayAppMode::Other => "empty_back.jpg",
        }
    }

    /// Inventory instance id of the selected `$EMPTYBACK` branch row.
    pub const fn instance_id(self) -> &'static str {
        match self {
            OverlayAppMode::Product => "F45-I0012",
            OverlayAppMode::Farm => "F45-I0013",
            OverlayAppMode::Factory => "F45-I0014",
            OverlayAppMode::Item => "F45-I0015",
            OverlayAppMode::Vehicle => "F45-I0016",
            OverlayAppMode::Public => "F45-I0017",
            OverlayAppMode::Other => "F45-I0018",
        }
    }

    /// Source line of the selected branch (`GUICtrlCreatePic($APPRES & …)`).
    pub const fn source_line(self) -> u32 {
        match self {
            OverlayAppMode::Product => 65942,
            OverlayAppMode::Farm => 65944,
            OverlayAppMode::Factory => 65946,
            OverlayAppMode::Item => 65948,
            OverlayAppMode::Vehicle => 65950,
            OverlayAppMode::Public => 65952,
            OverlayAppMode::Other => 65954,
        }
    }

    /// Short label of the branch (documentation/tests).
    pub const fn label(self) -> &'static str {
        match self {
            OverlayAppMode::Product => "Product",
            OverlayAppMode::Farm => "Farm",
            OverlayAppMode::Factory => "Factory",
            OverlayAppMode::Item => "Item",
            OverlayAppMode::Vehicle => "Vehicle",
            OverlayAppMode::Public => "Public",
            OverlayAppMode::Other => "Other",
        }
    }

    /// Map an [`EditorKind`] to its `$APPMODE` branch (Docklands, Research and
    /// World Map are not in the source switch → [`OverlayAppMode::Other`]).
    pub const fn from_editor_kind(kind: EditorKind) -> Self {
        match kind {
            EditorKind::Product => OverlayAppMode::Product,
            EditorKind::Farm => OverlayAppMode::Farm,
            EditorKind::Factory => OverlayAppMode::Factory,
            EditorKind::Item => OverlayAppMode::Item,
            EditorKind::Vehicle => OverlayAppMode::Vehicle,
            EditorKind::Public => OverlayAppMode::Public,
            EditorKind::Docklands | EditorKind::Research | EditorKind::WorldMap => {
                OverlayAppMode::Other
            }
        }
    }
}

/// Build the F45 control table for one `$APPMODE` branch.
///
/// Starts from `form_data_extra::form("F45").controls` (42 inventory rows):
/// keeps `CREATEBACKGROUND(1600,692,3)` (11 rows, 67741–67779), the selected
/// `$EMPTYBACK` surface (65942–65954, rect fixed to the 1448×652 GDI+ draw
/// area), `top_clear.bmp` (65955), the `Loading...` label (65956) and
/// `CREATEDEFBUTTONS(1600,692)` (22 rows, 65815–65874): **36 controls**.
fn build_display_controls(table: &ExtraFormSpec, mode: OverlayAppMode) -> Vec<ControlSpec> {
    let mut specs = Vec::with_capacity(36);
    for spec in table.controls {
        match spec.function {
            "CREATEBACKGROUND" | "CREATEDEFBUTTONS" => specs.push(*spec),
            "DISPLAYWINDOW" => {
                if spec.var == "$EMPTYBACK" {
                    if spec.instance == mode.instance_id() {
                        let mut chosen = *spec;
                        chosen.rect = EMPTY_BACK_DRAW_RECT;
                        chosen.image = mode.image_name();
                        specs.push(chosen);
                    }
                } else {
                    // top_clear.bmp (65955) and the Loading... label (65956).
                    specs.push(*spec);
                }
            }
            _ => {}
        }
    }
    specs
}

/// F45 control specs for `mode` (cached per mode; 36 controls).
pub fn display_window_controls(mode: OverlayAppMode) -> &'static [ControlSpec] {
    static CACHE: OnceLock<Vec<Vec<ControlSpec>>> = OnceLock::new();
    let all = CACHE.get_or_init(|| {
        let table = form_spec(DISPLAYWINDOW_FORM_ID);
        OverlayAppMode::ALL
            .iter()
            .map(|mode| build_display_controls(table, *mode))
            .collect()
    });
    &all[mode.index()]
}

/// The five `$EMPTYBACK` inventory rows not emitted at runtime for `mode`
/// (the other branches of the 65940–65953 `Switch`). `mode_row(mode)` is the
/// selected one.
pub fn unselected_empty_back_instances(mode: OverlayAppMode) -> Vec<&'static str> {
    OverlayAppMode::ALL
        .iter()
        .filter(|candidate| **candidate != mode)
        .map(|candidate| candidate.instance_id())
        .collect()
}

/// Options of [`TransitionOverlay::open_with_options`] / [`show_empty_gui`].
#[derive(Debug, Clone, Copy)]
pub struct DisplayWindowOptions {
    /// `$APPMODE` branch choosing the `$EMPTYBACK` picture.
    pub mode: OverlayAppMode,
    /// UI language for the `Loading...` label and the sidebar buttons
    /// (`GUI_TRANSLATE`/`GT` in `DISPLAYWINDOW`/`CREATEDEFBUTTONS`).
    pub lang: Lang,
    /// Editor origin (`$G_GUI_X, $G_GUI_Y`); `None` = centred 1600×692 editor
    /// origin on the primary monitor.
    pub position: Option<(i32, i32)>,
    /// `WinSetOnTop($EMPTYGUI, "", 1)` — set by `SHOWEMPTYGUI` (65991), not by
    /// plain `DISPLAYWINDOW`.
    pub topmost: bool,
    /// `$SHADE` parameter of `SHOWEMPTYGUI` (65987): 1 also desaturates and
    /// disables the parent window.
    pub shade: bool,
    /// `$G_DESATURATE_VALUE` (38341; INI default 0 at 55134). Desaturation is
    /// a no-op while 0, exactly like `DESATURATEGUI_ON` (74560).
    pub desaturate_value: i32,
    /// `GETPARENTGUI()` owner passed to `DESATURATEGUI_ON`/`_OFF`.
    pub parent: Option<HWND>,
    /// `$G_FLICKER` (38417, default 0). `SHOWSCREENSHOTGUI` only shows the
    /// empty GUI while 0; the non-zero branch is empty in the source.
    pub flicker: bool,
}

impl DisplayWindowOptions {
    /// Default options for one `$APPMODE` branch (English, centred, not
    /// topmost, no shading, `$G_DESATURATE_VALUE = 0`, no parent).
    pub fn for_mode(mode: OverlayAppMode) -> Self {
        Self {
            mode,
            lang: Lang::English,
            position: None,
            topmost: false,
            shade: false,
            desaturate_value: 0,
            parent: None,
            flicker: false,
        }
    }
}

impl Default for DisplayWindowOptions {
    fn default() -> Self {
        Self::for_mode(OverlayAppMode::Other)
    }
}

// ---------------------------------------------------------------------------
// DESATURATEGUI_ON / DESATURATEGUI_OFF (74559–74581 / 74541–74558)
// ---------------------------------------------------------------------------

/// Default `$STEP` of `DESATURATEGUI_ON` (74559): `-20`.
pub const DESATURATION_DEFAULT_STEP: i32 = -20;
/// Largest client edge accepted for capture/overlay (memory guard).
pub const DESATURATION_MAX_EDGE: i32 = 8192;
/// `PW_CLIENTONLY` (the windows-sys constant is not exported in the enabled
/// feature set).
const PW_CLIENTONLY: u32 = 1;

thread_local! {
    /// `$G_DESATURATEGUI <> 0` slot: only one desaturation guard may be
    /// active on the UI thread at a time (AutoIt 74561 is single-threaded).
    /// Keeping the slot per thread preserves that rule for the real UI loop
    /// without coupling independent test threads in one test binary.
    static DESAT_ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn take_desaturation_slot() -> bool {
    DESAT_ACTIVE.with(|slot| {
        if slot.get() {
            false
        } else {
            slot.set(true);
            true
        }
    })
}

fn release_desaturation_slot() {
    DESAT_ACTIVE.with(|slot| slot.set(false));
}

/// One GDI+ `HueSaturationLightness(0, saturation, 0)` pass scales HSL
/// saturation by `1 + saturation / 100`, clamped to `0.0..=2.0`:
/// `-100` → `0.0` (grayscale), `-50` → `0.5`, `0` → `1.0` (identity),
/// `+100` → `2.0` (maximum).
pub fn saturation_factor(saturation: i32) -> f32 {
    (1.0 + saturation as f32 / 100.0).clamp(0.0, 2.0)
}

fn adjust_saturation_rgb(r: u8, g: u8, b: u8, factor: f32) -> [u8; 3] {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    if delta <= f32::EPSILON {
        return [r, g, b];
    }
    let lightness = (max + min) / 2.0;
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let saturation = (saturation * factor).clamp(0.0, 1.0);
    let hue = if (max - rf).abs() <= f32::EPSILON {
        let mut h = ((gf - bf) / delta) % 6.0;
        if h < 0.0 {
            h += 6.0;
        }
        h * 60.0
    } else if (max - gf).abs() <= f32::EPSILON {
        ((bf - rf) / delta + 2.0) * 60.0
    } else {
        ((rf - gf) / delta + 4.0) * 60.0
    };
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let h_prime = (hue / 60.0).rem_euclid(6.0);
    let x = chroma * (1.0 - (h_prime % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h_prime as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let to_u8 = |value: f32| -> u8 { (value * 255.0).round().clamp(0.0, 255.0) as u8 };
    [to_u8(r1 + m), to_u8(g1 + m), to_u8(b1 + m)]
}

/// Pure port of one GDI+ `HueSaturationLightness(0, saturation, 0)` pass
/// (74573–74574).
///
/// HSL saturation is multiplied by [`saturation_factor`] and clamped to
/// `0..=1`; hue and HSL lightness are unchanged; alpha is preserved. Unlike
/// GDI+ (which drifts by ±1–3 levels even at `saturation = 0`), `saturation
/// == 0` is an exact identity. Values outside `-100..=100` clamp through
/// [`saturation_factor`].
pub fn desaturate_rgba(image: &RgbaImage, saturation: i32) -> RgbaImage {
    let factor = saturation_factor(saturation);
    if factor == 1.0 {
        return image.clone();
    }
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let [nr, ng, nb] = adjust_saturation_rgb(r, g, b, factor);
        pixel.0 = [nr, ng, nb, a];
    }
    out
}

/// AutoIt `For $S = 0 To $SATURATION Step $STEP` schedule (74572).
///
/// Returns `[0, step, 2*step, ...]` while the counter has not passed
/// `saturation` in the direction of `step` (`-50, -25` → `[0, -25, -50]`;
/// `-50, -20` → `[0, -20, -40]`). A direction mismatch (e.g. a positive
/// saturation with the default negative step) yields an empty schedule, like
/// the AutoIt `For` loop. `step == 0` returns `[0]` (the legacy loop would
/// never terminate).
pub fn desaturation_step_schedule(saturation: i32, step: i32) -> Vec<i32> {
    let mut out = Vec::new();
    if step == 0 {
        out.push(0);
        return out;
    }
    let mut value = 0i32;
    if step > 0 {
        while value <= saturation {
            out.push(value);
            let Some(next) = value.checked_add(step) else {
                break;
            };
            value = next;
        }
    } else {
        while value >= saturation {
            out.push(value);
            let Some(next) = value.checked_add(step) else {
                break;
            };
            value = next;
        }
    }
    out
}

/// Final frame of the AutoIt `DESATURATEGUI_ON` loop: one
/// [`desaturate_rgba`] pass per scheduled step, in order (each pass quantizes
/// like `BitmapApplyEffect` on a 32bpp bitmap, so repeated steps accumulate
/// multiplicatively in HSL, e.g. steps `-25, -50` give 0.75 × 0.5).
pub fn desaturate_rgba_steps(image: &RgbaImage, saturation: i32, step: i32) -> RgbaImage {
    let mut current = image.clone();
    for value in desaturation_step_schedule(saturation, step) {
        current = desaturate_rgba(&current, value);
    }
    current
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn module_instance() -> windows_sys::Win32::Foundation::HINSTANCE {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

/// Screen rectangle `(x, y, width, height)` of `parent`'s client area, or
/// `None` when `parent` is not a live window.
pub fn client_area_rect(parent: HWND) -> Option<(i32, i32, i32, i32)> {
    if parent.is_null() || unsafe { IsWindow(parent) } == 0 {
        return None;
    }
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(parent, &mut rect) } == 0 {
        return None;
    }
    let mut origin = POINT { x: 0, y: 0 };
    if unsafe { ClientToScreen(parent, &mut origin) } == 0 {
        return None;
    }
    Some((
        origin.x,
        origin.y,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ))
}

fn dib_has_color(bits: *const c_void, len: usize) -> bool {
    let bytes = unsafe { std::slice::from_raw_parts(bits as *const u8, len) };
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| (pixel[0] | pixel[1] | pixel[2]) != 0)
}

/// Capture the client area `rect = (screen_x, screen_y, width, height)` of
/// `parent` as an opaque RGBA image.
///
/// Capture order (first non-blank frame wins):
/// 1. `PrintWindow(parent, hdc, PW_CLIENTONLY | PW_RENDERFULLCONTENT)`;
/// 2. `WM_PRINTCLIENT` with `PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND`;
/// 3. `BitBlt` from the parent client DC (`GetDC(parent)`);
/// 4. desktop `BitBlt` at the client origin (the source's
///    `_SCREENCAPTURE_CAPTURE`, restricted to the client area).
///
/// An all-black result from every method is returned as `Err` so callers
/// never paint a black overlay over a blank, minimized or off-screen parent.
pub fn capture_window_client(
    parent: HWND,
    rect: (i32, i32, i32, i32),
) -> Result<RgbaImage, String> {
    if parent.is_null() || unsafe { IsWindow(parent) } == 0 {
        return Err("parent is not a live window".to_owned());
    }
    let (origin_x, origin_y, width, height) = rect;
    if width <= 0 || height <= 0 {
        return Err(format!("parent client area is empty ({width}×{height})"));
    }
    if width > DESATURATION_MAX_EDGE || height > DESATURATION_MAX_EDGE {
        return Err(format!(
            "parent client area {width}×{height} exceeds the {DESATURATION_MAX_EDGE}px capture limit"
        ));
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("GetDC(NULL) failed".to_owned());
        }
        let result = (|| -> Result<RgbaImage, String> {
            let memory = CreateCompatibleDC(screen);
            if memory.is_null() {
                return Err("CreateCompatibleDC failed".to_owned());
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                memory,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(memory);
                return Err("CreateDIBSection failed for the desaturation capture".to_owned());
            }
            let old = SelectObject(memory, bitmap as HGDIOBJ);
            let len = (width as usize) * (height as usize) * 4;
            let mut attempts: Vec<String> = Vec::new();
            let mut captured = false;

            std::ptr::write_bytes(bits as *mut u8, 0, len);
            let print_result = PrintWindow(parent, memory, PW_CLIENTONLY | PW_RENDERFULLCONTENT);
            if print_result != 0 && dib_has_color(bits, len) {
                captured = true;
            } else {
                if print_result != 0 {
                    attempts
                        .push("PrintWindow(RENDERFULLCONTENT) produced a blank frame".to_owned());
                } else {
                    attempts.push("PrintWindow(RENDERFULLCONTENT) failed".to_owned());
                }
                std::ptr::write_bytes(bits as *mut u8, 0, len);
                let plain = PrintWindow(parent, memory, PW_CLIENTONLY);
                if plain != 0 && dib_has_color(bits, len) {
                    captured = true;
                } else if plain != 0 {
                    attempts.push("PrintWindow produced a blank frame".to_owned());
                } else {
                    attempts.push("PrintWindow failed".to_owned());
                }
            }

            if !captured {
                std::ptr::write_bytes(bits as *mut u8, 0, len);
                let flags = (PRF_CLIENT | PRF_CHILDREN | PRF_ERASEBKGND) as isize;
                let _ = SendMessageW(parent, WM_PRINTCLIENT, memory as usize, flags);
                if dib_has_color(bits, len) {
                    captured = true;
                } else {
                    attempts.push("WM_PRINTCLIENT produced a blank frame".to_owned());
                }
            }

            if !captured {
                std::ptr::write_bytes(bits as *mut u8, 0, len);
                let source = GetDC(parent);
                if source.is_null() {
                    attempts.push("GetDC(parent) failed".to_owned());
                } else {
                    let ok = BitBlt(memory, 0, 0, width, height, source, 0, 0, SRCCOPY) != 0;
                    ReleaseDC(parent, source);
                    if ok && dib_has_color(bits, len) {
                        captured = true;
                    } else {
                        attempts.push(
                            "BitBlt from the parent client DC produced a blank frame".to_owned(),
                        );
                    }
                }
            }

            if !captured {
                std::ptr::write_bytes(bits as *mut u8, 0, len);
                let ok = BitBlt(
                    memory, 0, 0, width, height, screen, origin_x, origin_y, SRCCOPY,
                ) != 0;
                if ok && dib_has_color(bits, len) {
                    captured = true;
                } else {
                    attempts.push(
                        "desktop BitBlt produced a blank frame (window off-screen, minimized or black)"
                            .to_owned(),
                    );
                }
            }

            let result = if captured {
                let raw = std::slice::from_raw_parts(bits as *const u8, len);
                let mut rgba = vec![0u8; len];
                for (index, pixel) in raw.as_chunks::<4>().0.iter().enumerate() {
                    rgba[index * 4] = pixel[2];
                    rgba[index * 4 + 1] = pixel[1];
                    rgba[index * 4 + 2] = pixel[0];
                    rgba[index * 4 + 3] = 255;
                }
                RgbaImage::from_raw(width as u32, height as u32, rgba)
                    .ok_or_else(|| "capture buffer size mismatch".to_owned())
            } else {
                Err(format!("capture failed: {}", attempts.join("; ")))
            };
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(memory);
            result
        })();
        ReleaseDC(std::ptr::null_mut(), screen);
        result
    }
}

fn frame_is_blank(image: &RgbaImage) -> bool {
    image
        .pixels()
        .all(|pixel| (pixel.0[0] | pixel.0[1] | pixel.0[2]) == 0)
}

fn create_frame_bitmap(frame: &RgbaImage) -> Result<HBITMAP, String> {
    let (width, height) = frame.dimensions();
    if width == 0
        || height == 0
        || width > DESATURATION_MAX_EDGE as u32
        || height > DESATURATION_MAX_EDGE as u32
    {
        return Err(format!(
            "desaturation frame {width}×{height} is empty or exceeds the limit"
        ));
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("GetDC(NULL) failed".to_owned());
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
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
        ReleaseDC(std::ptr::null_mut(), screen);
        if bitmap.is_null() || bits.is_null() {
            return Err("CreateDIBSection failed for the desaturation overlay".to_owned());
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (width * height * 4) as usize);
        for (index, pixel) in frame.pixels().enumerate() {
            let [r, g, b, a] = pixel.0;
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        Ok(bitmap)
    }
}

fn create_overlay_child(
    parent: HWND,
    width: i32,
    height: i32,
    frame: &RgbaImage,
) -> Result<(HWND, HBITMAP), String> {
    let bitmap = create_frame_bitmap(frame)?;
    let class = wide("STATIC");
    let title = wide("");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_CHILD | SS_BITMAP,
            0,
            0,
            width,
            height,
            parent,
            std::ptr::null_mut(),
            module_instance(),
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        unsafe {
            let _ = DeleteObject(bitmap as HGDIOBJ);
        }
        return Err("CreateWindowExW failed for the desaturation overlay".to_owned());
    }
    unsafe {
        SendMessageW(hwnd, STM_SETIMAGE, IMAGE_BITMAP as WPARAM, bitmap as isize);
        SetWindowPos(hwnd, HWND_TOP, 0, 0, width, height, SWP_NOACTIVATE);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Ok((hwnd, bitmap))
}

/// Capture callback for [`Desaturation::on_with_capture`]: receives the parent
/// handle and its client-area screen rect `(x, y, width, height)` and returns
/// the frame to desaturate.
pub type DesaturationCapture<'a> =
    &'a dyn Fn(HWND, (i32, i32, i32, i32)) -> Result<RgbaImage, String>;

/// `DESATURATEGUI_ON` / `DESATURATEGUI_OFF` (74559–74581 / 74541–74558).
///
/// `on` disables the parent, captures its client area, applies the
/// cumulative HSL saturation effect of the AutoIt step loop and shows the
/// final frame in a non-focusable child `STATIC` (`SS_BITMAP`) covering the
/// client area at the top of the parent's sibling z-order (so owned dialogs
/// stay above the shaded parent). `off()` / `Drop` destroys the overlay,
/// frees the bitmap and re-enables (and foregrounds) the parent.
///
/// `$G_DESATURATE_VALUE = 0` returns `None` (default INI value 0, 55134), as
/// does an already-active effect (the `$G_DESATURATEGUI` single slot) or a
/// null/dead parent. When capture fails or produces a blank (all-black) frame
/// — e.g. an off-screen/minimized/empty parent — the guard is still returned
/// (`painted() == false`, `overlay_hwnd() == None`, `last_error()` explains),
/// and no overlay window is shown.
#[derive(Debug)]
pub struct Desaturation {
    parent: HWND,
    overlay: Option<HWND>,
    bitmap: Option<HBITMAP>,
    painted: bool,
    last_error: Option<String>,
    painted_frame: Option<RgbaImage>,
    saturation: i32,
    step: i32,
}

impl Desaturation {
    /// `DESATURATEGUI_ON($PARENT, $SATURATION, $STEP = -20)` with the real
    /// client-area capture ([`capture_window_client`]).
    ///
    /// `None` when `saturation == 0` (`$G_DESATURATE_VALUE = 0`), when
    /// `parent` is null/not a window, or when another [`Desaturation`] is
    /// currently active (AutoIt `$G_DESATURATEGUI <> 0`).
    pub fn on(parent: HWND, saturation: i32) -> Option<Self> {
        Self::on_with_capture(
            parent,
            saturation,
            DESATURATION_DEFAULT_STEP,
            &|parent, rect| capture_window_client(parent, rect),
        )
    }

    /// Test/evidence variant of [`Self::on`] with an explicit `$STEP` and an
    /// injected capture callback (the default capture needs a real on-screen
    /// parent; tests pass a synthetic frame or an error here). Semantics,
    /// validation, single-slot rule, overlay creation and cleanup are
    /// identical to [`Self::on`].
    pub fn on_with_capture(
        parent: HWND,
        saturation: i32,
        step: i32,
        capture: DesaturationCapture<'_>,
    ) -> Option<Self> {
        if saturation == 0 || parent.is_null() || unsafe { IsWindow(parent) } == 0 {
            return None;
        }
        if !take_desaturation_slot() {
            return None;
        }
        let mut guard = Self {
            parent,
            overlay: None,
            bitmap: None,
            painted: false,
            last_error: None,
            painted_frame: None,
            saturation,
            step,
        };
        unsafe {
            EnableWindow(parent, 0);
        }
        let Some(rect) = client_area_rect(parent) else {
            guard.last_error = Some("parent client area is unavailable".to_owned());
            return Some(guard);
        };
        let (_origin_x, _origin_y, width, height) = rect;
        if width <= 0 || height <= 0 {
            guard.last_error = Some(format!("parent client area is empty ({width}×{height})"));
            return Some(guard);
        }
        if width > DESATURATION_MAX_EDGE || height > DESATURATION_MAX_EDGE {
            guard.last_error = Some(format!(
                "parent client area {width}×{height} exceeds the {DESATURATION_MAX_EDGE}px limit"
            ));
            return Some(guard);
        }
        let frame = match capture(parent, rect) {
            Ok(frame) => frame,
            Err(error) => {
                guard.last_error = Some(error);
                return Some(guard);
            }
        };
        if frame.width() == 0 || frame.height() == 0 {
            guard.last_error = Some("captured frame is empty".to_owned());
            return Some(guard);
        }
        if frame_is_blank(&frame) {
            guard.last_error =
                Some("captured frame is blank (all black); no overlay shown".to_owned());
            return Some(guard);
        }
        let mut painted = desaturate_rgba_steps(&frame, saturation, step);
        if painted.dimensions() != (width as u32, height as u32) {
            painted = image::imageops::resize(
                &painted,
                width as u32,
                height as u32,
                image::imageops::FilterType::Triangle,
            );
        }
        match create_overlay_child(parent, width, height, &painted) {
            Ok((hwnd, bitmap)) => {
                guard.overlay = Some(hwnd);
                guard.bitmap = Some(bitmap);
                guard.painted = true;
                guard.painted_frame = Some(painted);
            }
            Err(error) => {
                guard.last_error = Some(error);
            }
        }
        Some(guard)
    }

    /// The disabled parent window.
    pub fn parent(&self) -> HWND {
        self.parent
    }

    /// Whether the desaturated frame was painted in an overlay child.
    pub fn painted(&self) -> bool {
        self.painted
    }

    /// Handle of the overlay child `STATIC` (`None` when capture/creation
    /// failed or the overlay was already closed — `Desaturation` is consumed
    /// by [`Self::off`], so callers can retain the handle for checks).
    pub fn overlay_hwnd(&self) -> Option<HWND> {
        self.overlay
    }

    /// Why the effect was not painted (`None` when `painted()` is true).
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// The exact desaturated frame installed in the overlay (`None` when not
    /// painted). Alpha comes from the captured/seam frame; hue and HSL
    /// lightness are preserved, saturation is scaled per the step schedule.
    pub fn painted_frame(&self) -> Option<&RgbaImage> {
        self.painted_frame.as_ref()
    }

    /// `$SATURATION` argument passed to `DESATURATEGUI_ON`.
    pub fn saturation(&self) -> i32 {
        self.saturation
    }

    /// `$STEP` argument (`-20` in AutoIt; `-25` for `SHOWEMPTYGUI`).
    pub fn step(&self) -> i32 {
        self.step
    }

    /// `DESATURATEGUI_OFF($PARENT, $RESTORE = 1)`: destroy the overlay, free
    /// the bitmap and re-enable + activate the parent. Idempotent by
    /// consumption; the untouched parent is revealed (no restore bitmap is
    /// needed).
    pub fn off(self) {
        drop(self);
    }
}

impl Drop for Desaturation {
    fn drop(&mut self) {
        if let Some(hwnd) = self.overlay.take()
            && !hwnd.is_null()
            && unsafe { IsWindow(hwnd) } != 0
        {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        if let Some(bitmap) = self.bitmap.take() {
            unsafe {
                let _ = DeleteObject(bitmap as HGDIOBJ);
            }
        }
        release_desaturation_slot();
        if !self.parent.is_null() && unsafe { IsWindow(self.parent) } != 0 {
            unsafe {
                EnableWindow(self.parent, 1);
                if !crate::native::offscreen_ui_enabled() {
                    SetForegroundWindow(self.parent);
                }
            }
        }
        self.painted = false;
    }
}

/// Native F45 `$EMPTYGUI` transition overlay (`DISPLAYWINDOW` 65929–65986).
pub struct TransitionOverlay {
    pub form: NativeForm,
    pub mode: OverlayAppMode,
    background_bitmap: Option<HBITMAP>,
    desaturation: Option<Desaturation>,
}

impl TransitionOverlay {
    /// `DISPLAYWINDOW($SHADE = 1)` with default options for `mode`.
    pub fn open(
        mode: OverlayAppMode,
        position: Option<(i32, i32)>,
        resources: &Resources,
    ) -> Result<Self, String> {
        let options = DisplayWindowOptions {
            position,
            ..DisplayWindowOptions::for_mode(mode)
        };
        Self::open_with_options(options, resources)
    }

    /// Create the F45 window (36 native controls + 2 context menus), show it
    /// and optionally set topmost / disable the parent for `$SHADE`.
    pub fn open_with_options(
        options: DisplayWindowOptions,
        resources: &Resources,
    ) -> Result<Self, String> {
        let table = form_spec(DISPLAYWINDOW_FORM_ID);
        let window = table.window;
        let (x, y) = options.position.unwrap_or_else(centered_editor_origin);
        let form = NativeForm::create(
            &window,
            display_window_controls(options.mode),
            table.menus,
            resources,
            options.lang,
            CreateOptions {
                position: Some((x, y)),
                owner: None,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        // The generated table carries the 700×315 bitmap; replace it with the
        // 1448×652 scaled image of the original GDI+ draw (65983).
        let mut background_bitmap = None;
        if let Some(hwnd) = form.hwnd_by_var("$EMPTYBACK") {
            if let Some(bitmap) = set_scaled_bitmap(
                hwnd,
                resources,
                options.mode.image_name(),
                EMPTY_BACK_DRAW_RECT.w,
                EMPTY_BACK_DRAW_RECT.h,
            ) {
                background_bitmap = Some(bitmap);
            }
        }
        let desaturation = if options.shade && options.desaturate_value != 0 {
            options
                .parent
                .and_then(|parent| Desaturation::on(parent, options.desaturate_value))
        } else {
            None
        };
        form.show();
        if options.topmost {
            form.set_topmost(true);
        }
        Ok(Self {
            form,
            mode: options.mode,
            background_bitmap,
            desaturation,
        })
    }

    /// `WinSetOnTop($EMPTYGUI, "", 1/0)`.
    pub fn set_topmost(&self, topmost: bool) {
        self.form.set_topmost(topmost);
    }

    /// Whether the overlay currently has `WS_EX_TOPMOST`.
    pub fn is_topmost(&self) -> bool {
        self.form.is_topmost()
    }

    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.form.is_visible()
    }

    pub fn is_alive(&self) -> bool {
        self.form.is_alive()
    }

    pub fn show(&self) {
        self.form.show();
    }

    pub fn hide(&self) {
        self.form.hide();
    }

    /// `_GUIDelete($EMPTYGUI)` (66026): hide/destroy the window now (the
    /// desaturated parent is re-enabled and the scaled bitmap released).
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for TransitionOverlay {
    fn drop(&mut self) {
        // DESATURATEGUI_OFF before deleting the window, like HIDEEMPTYGUI.
        drop(self.desaturation.take());
        if !self.form.hwnd.is_null() && unsafe { IsWindow(self.form.hwnd) } != 0 {
            unsafe {
                DestroyWindow(self.form.hwnd);
            }
        }
        if let Some(bitmap) = self.background_bitmap.take() {
            unsafe {
                DeleteObject(bitmap as HGDIOBJ);
            }
        }
    }
}

/// `SHOWEMPTYGUI($SHADE = 1)` (65987–65993).
///
/// Singleton like `$EMPTYGUI`: returns `Ok(false)` when `slot` already holds
/// an overlay. Otherwise creates + shows the F45 overlay with
/// `WinSetOnTop($EMPTYGUI, "", 1)` and, for `options.shade`, disables
/// `options.parent` when `options.desaturate_value <> 0`.
pub fn show_empty_gui(
    slot: &mut Option<TransitionOverlay>,
    options: DisplayWindowOptions,
    resources: &Resources,
) -> Result<bool, String> {
    if slot.is_some() {
        return Ok(false);
    }
    let options = DisplayWindowOptions {
        topmost: true,
        ..options
    };
    *slot = Some(TransitionOverlay::open_with_options(options, resources)?);
    Ok(true)
}

/// `SHOWSCREENSHOTGUI($SHADE = 1, $HBITMAP = 0)` (65994–65999): only the
/// `$G_FLICKER = 0` branch has code (`SHOWEMPTYGUI($SHADE)`); a non-zero
/// `$G_FLICKER` (source default 0, 38417) does nothing.
pub fn show_screenshot_gui(
    slot: &mut Option<TransitionOverlay>,
    options: DisplayWindowOptions,
    resources: &Resources,
) -> Result<bool, String> {
    if options.flicker {
        return Ok(false);
    }
    show_empty_gui(slot, options, resources)
}

/// `HIDEEMPTYGUI($SHADE = 0)` (66000–66028): re-enables the parent window
/// (`DESATURATEGUI_OFF`) and deletes `$EMPTYGUI`. Returns `true` when an
/// overlay was open. The 15-step GDI+ fill-rect close animation (`$SHADE = 0`)
/// and the busy cursor are not drawn.
pub fn hide_empty_gui(slot: &mut Option<TransitionOverlay>, _shade: bool) -> bool {
    match slot.take() {
        Some(overlay) => {
            overlay.close();
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// F05 TITLESPLASH
// ---------------------------------------------------------------------------

/// Options of [`TitlesSplash::open`].
#[derive(Debug, Clone, Copy)]
pub struct TitlesSplashOptions<'a> {
    /// `$BK` background bitmap: [`TITLE_DEFAULT_BACKGROUND`] (default) or
    /// [`TITLE_EXTRACT_BACKGROUND`] (`bigback4.bmp`, INILOAD 55391).
    pub background: &'a str,
    /// Editor origin (`$G_GUI_X, $G_GUI_Y`); `None` = centred 1600×692 editor
    /// origin on the primary monitor (the splash is then screen-centred).
    pub position: Option<(i32, i32)>,
}

impl Default for TitlesSplashOptions<'_> {
    fn default() -> Self {
        Self {
            background: TITLE_DEFAULT_BACKGROUND,
            position: None,
        }
    }
}

/// F05 control table with the runtime `$BK` image applied to `$BACKPIC`
/// (43313–43314).
pub fn titles_splash_controls(background: &str) -> &'static [ControlSpec] {
    let table = form_spec(TITLESPLASH_FORM_ID);
    let background = leak_str(background);
    let mut specs = table.controls.to_vec();
    for spec in &mut specs {
        if spec.var == "$BACKPIC" {
            spec.image = background;
        }
    }
    Box::leak(specs.into_boxed_slice())
}

thread_local! {
    /// Live F05 wheel timers on this UI thread: timer id -> stable heap pointer
    /// of the owning `Box<WheelPlayback>`. `SetTimer`/`TimerProc` are
    /// thread-affine; `WheelPlayback::stop_timer` removes the entry before the
    /// box can be dropped.
    static WHEEL_TIMERS: RefCell<HashMap<usize, *mut WheelPlayback>> =
        RefCell::new(HashMap::new());
}

fn register_wheel_timer(id: usize, playback: *mut WheelPlayback) {
    WHEEL_TIMERS.with(|timers| {
        timers.borrow_mut().insert(id, playback);
    });
}

fn unregister_wheel_timer(id: usize) {
    WHEEL_TIMERS.with(|timers| {
        timers.borrow_mut().remove(&id);
    });
}

/// `SetTimer` callback (`lpTimerFunc`) for F05 wheel playback. Fires on the UI
/// thread that created the splash while it pumps messages; the `RefCell` borrow
/// is released before ticking because a tick that finishes a finite animation
/// stops the timer and unregisters itself.
unsafe extern "system" fn wheel_timer_proc(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    let pointer = WHEEL_TIMERS.with(|timers| timers.borrow().get(&id).copied());
    if let Some(pointer) = pointer {
        // SAFETY: `pointer` is the stable heap address of the live
        // `Box<WheelPlayback>` registered for this timer id. It is unregistered
        // in `stop_timer` before destruction and timers only dispatch on their
        // creating (UI) thread, so no aliasing or use-after-free can occur.
        let playback = unsafe { &mut *pointer };
        playback.tick(Instant::now());
    }
}

/// Animated F05 `$HGIF01` wheel: composited opaque frames, per-frame delays,
/// loop bookkeeping and the `STM_SETIMAGE` bitmap currently installed.
struct WheelPlayback {
    hwnd: HWND,
    bitmap: HBITMAP,
    frames: Vec<RgbaImage>,
    delays_ms: Vec<u32>,
    loop_count: Option<u16>,
    frame_index: usize,
    elapsed_in_frame_ms: u32,
    cycles_completed: u32,
    finished: bool,
    timer_hwnd: HWND,
    timer_id: usize,
    timer_interval_ms: u32,
    last_tick: Instant,
    paints: u64,
}

impl WheelPlayback {
    fn new(
        hwnd: HWND,
        frames: Vec<RgbaImage>,
        delays_ms: Vec<u32>,
        loop_count: Option<u16>,
    ) -> Result<Self, String> {
        let first = frames
            .first()
            .ok_or_else(|| "wheel GIF has no frames".to_owned())?;
        let bitmap = create_frame_bitmap(first)?;
        unsafe {
            SendMessageW(hwnd, STM_SETIMAGE, IMAGE_BITMAP as WPARAM, bitmap as isize);
        }
        let finished = frames.len() <= 1;
        Ok(Self {
            hwnd,
            bitmap,
            frames,
            delays_ms,
            loop_count,
            frame_index: 0,
            elapsed_in_frame_ms: 0,
            cycles_completed: 0,
            finished,
            timer_hwnd: std::ptr::null_mut(),
            timer_id: 0,
            timer_interval_ms: 0,
            last_tick: Instant::now(),
            paints: 1,
        })
    }

    fn start_timer(&mut self) {
        if self.finished || self.frames.len() <= 1 || self.timer_id != 0 {
            return;
        }
        let interval = self
            .delays_ms
            .iter()
            .copied()
            .min()
            .unwrap_or(TITLE_WHEEL_MIN_DELAY_MS)
            .clamp(TITLE_WHEEL_MIN_DELAY_MS, TITLE_WHEEL_MAX_TIMER_MS);
        self.timer_interval_ms = interval;
        let pointer: *mut WheelPlayback = self;
        let id = unsafe {
            SetTimer(
                self.hwnd,
                self.hwnd as usize,
                interval,
                Some(wheel_timer_proc),
            )
        };
        if id != 0 {
            self.timer_id = id;
            self.timer_hwnd = self.hwnd;
            register_wheel_timer(id, pointer);
        }
    }

    fn stop_timer(&mut self) {
        if self.timer_id != 0 {
            unregister_wheel_timer(self.timer_id);
            if !self.timer_hwnd.is_null() {
                unsafe {
                    let _ = KillTimer(self.timer_hwnd, self.timer_id);
                }
            }
            self.timer_id = 0;
        }
    }

    /// Install `frames[index]` on the wheel `STATIC` (`STM_SETIMAGE`, replacing
    /// and deleting the previous DIB) and reset the frame clock.
    fn paint_frame(&mut self, index: usize) -> bool {
        let Some(frame) = self.frames.get(index) else {
            return false;
        };
        if self.hwnd.is_null() || unsafe { IsWindow(self.hwnd) } == 0 {
            return false;
        }
        let Ok(bitmap) = create_frame_bitmap(frame) else {
            return false;
        };
        unsafe {
            SendMessageW(
                self.hwnd,
                STM_SETIMAGE,
                IMAGE_BITMAP as WPARAM,
                bitmap as isize,
            );
        }
        if !self.bitmap.is_null() && self.bitmap != bitmap {
            unsafe {
                let _ = DeleteObject(self.bitmap as HGDIOBJ);
            }
        }
        self.bitmap = bitmap;
        self.frame_index = index;
        self.elapsed_in_frame_ms = 0;
        self.paints += 1;
        true
    }

    fn tick(&mut self, now: Instant) -> bool {
        if now <= self.last_tick {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;
        let ms = elapsed.as_millis();
        if ms == 0 {
            return false;
        }
        let dt = ms.min(u128::from(u32::MAX)) as u32;
        self.advance(dt)
    }

    /// Advance playback by `dt_ms`, honoring per-frame delays and the GIF loop
    /// count. Returns `true` when a new frame was painted on the control.
    fn advance(&mut self, dt_ms: u32) -> bool {
        if self.finished || self.frames.len() <= 1 || dt_ms == 0 {
            return false;
        }
        let cycle_ms: u64 = self
            .delays_ms
            .iter()
            .map(|&delay| u64::from(delay.max(TITLE_WHEEL_MIN_DELAY_MS)))
            .sum();
        if cycle_ms == 0 {
            self.finished = true;
            self.stop_timer();
            return false;
        }
        // Raw NETSCAPE semantics: absent = one pass, 0 = endless, n = n extra
        // repetitions after the first play (n + 1 passes total).
        let total_plays: Option<u64> = match self.loop_count {
            None => Some(1),
            Some(0) => None,
            Some(repeats) => Some(u64::from(repeats) + 1),
        };
        let mut remaining = u64::from(dt_ms);
        let mut changed = false;
        while remaining > 0 {
            let delay = u64::from(self.delays_ms[self.frame_index].max(TITLE_WHEEL_MIN_DELAY_MS));
            let elapsed = u64::from(self.elapsed_in_frame_ms);
            let need = delay.saturating_sub(elapsed);
            if remaining < need {
                self.elapsed_in_frame_ms = (elapsed + remaining).min(u64::from(u32::MAX)) as u32;
                break;
            }
            remaining -= need;
            if self.frame_index + 1 < self.frames.len() {
                let next = self.frame_index + 1;
                if !self.paint_frame(next) {
                    self.finished = true;
                    break;
                }
                changed = true;
            } else {
                self.cycles_completed = self.cycles_completed.saturating_add(1);
                let done =
                    total_plays.is_some_and(|total| u64::from(self.cycles_completed) >= total);
                if done {
                    self.finished = true;
                    self.elapsed_in_frame_ms = self.delays_ms[self.frame_index];
                    break;
                }
                if !self.paint_frame(0) {
                    self.finished = true;
                    break;
                }
                changed = true;
            }
            // Fast-forward whole cycles while at frame 0 so a huge `dt` stays
            // cheap (finite animations keep the final pass to finish normally).
            if self.frame_index == 0 && remaining >= cycle_ms {
                if let Some(total) = total_plays {
                    let cycles_left = total.saturating_sub(u64::from(self.cycles_completed));
                    let skip = (remaining / cycle_ms).min(cycles_left.saturating_sub(1));
                    if skip > 0 {
                        self.cycles_completed = self
                            .cycles_completed
                            .saturating_add(skip.min(u64::from(u32::MAX)) as u32);
                        remaining -= skip * cycle_ms;
                    }
                } else {
                    let skip = remaining / cycle_ms;
                    if skip > 0 {
                        self.cycles_completed = self
                            .cycles_completed
                            .saturating_add(skip.min(u64::from(u32::MAX)) as u32);
                        remaining -= skip * cycle_ms;
                    }
                }
            }
        }
        if self.finished {
            self.stop_timer();
        }
        changed
    }

    fn shutdown(&mut self) {
        self.stop_timer();
        if !self.hwnd.is_null() {
            unsafe {
                if IsWindow(self.hwnd) != 0 {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
            self.hwnd = std::ptr::null_mut();
        }
        if !self.bitmap.is_null() {
            unsafe {
                let _ = DeleteObject(self.bitmap as HGDIOBJ);
            }
            self.bitmap = std::ptr::null_mut();
        }
    }
}

impl Drop for WheelPlayback {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Crop `$BK` at [`TITLE_WHEEL_POS`] to `width x height`, falling back to the
/// GIF's logical background colour (or black) for unavailable/out-of-range
/// pixels. Every pixel is forced opaque.
fn load_wheel_backdrop(
    resources: &Resources,
    background: &str,
    width: u32,
    height: u32,
    matte: [u8; 3],
) -> RgbaImage {
    let mut backdrop = RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([matte[0], matte[1], matte[2], 255]),
    );
    let Some(path) = resources.res_file(background) else {
        return backdrop;
    };
    let decoded = image::ImageReader::open(&path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.decode().ok())
        .map(|image| image.to_rgba8());
    let Some(background) = decoded else {
        return backdrop;
    };
    let bg_w = background.width();
    let bg_h = background.height();
    for y in 0..height {
        let sy = TITLE_WHEEL_POS.1 + y as i32;
        if sy < 0 || sy >= bg_h as i32 {
            continue;
        }
        for x in 0..width {
            let sx = TITLE_WHEEL_POS.0 + x as i32;
            if sx < 0 || sx >= bg_w as i32 {
                continue;
            }
            let pixel = background.get_pixel(sx as u32, sy as u32);
            backdrop.put_pixel(x, y, image::Rgba([pixel.0[0], pixel.0[1], pixel.0[2], 255]));
        }
    }
    backdrop
}

/// Alpha-composite one full-canvas GIF frame over the opaque backdrop crop.
fn composite_wheel_frame(
    frame: &GifFrame,
    width: u32,
    height: u32,
    backdrop: &RgbaImage,
) -> Result<RgbaImage, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "wheel frame dimensions overflow".to_owned())?;
    if frame.rgba.len() != expected {
        return Err(format!(
            "wheel frame buffer has {} bytes, expected {expected}",
            frame.rgba.len()
        ));
    }
    let mut output = backdrop.clone();
    for (index, pixel) in output.pixels_mut().enumerate() {
        let source = &frame.rgba[index * 4..index * 4 + 4];
        let alpha = u32::from(source[3]);
        if alpha == 0 {
            continue;
        }
        if alpha == 255 {
            pixel.0 = [source[0], source[1], source[2], 255];
        } else {
            let inverse = 255 - alpha;
            for channel in 0..3 {
                let blended = (u32::from(source[channel]) * alpha
                    + u32::from(pixel.0[channel]) * inverse
                    + 127)
                    / 255;
                pixel.0[channel] = blended as u8;
            }
            pixel.0[3] = 255;
        }
    }
    Ok(output)
}

/// Native F05 title splash (`TITLESPLASH` 43308–43317).
pub struct TitlesSplash {
    pub form: NativeForm,
    /// Leaked `$BK` file name shown by `$BACKPIC`.
    pub background: &'static str,
    wheel: Option<Box<WheelPlayback>>,
    gif_error: Option<String>,
}

impl TitlesSplash {
    /// `TITLESPLASH($BK)`: creates and shows the 748×590 layered popup.
    ///
    /// Position: `$G_GUI_X + (1600-748)/2, $G_GUI_Y + (692-590)/2` (43309–43310).
    pub fn open(options: TitlesSplashOptions<'_>, resources: &Resources) -> Result<Self, String> {
        let table = form_spec(TITLESPLASH_FORM_ID);
        let background = leak_str(options.background);
        let position = options.position.map(|(editor_x, editor_y)| {
            (
                editor_x + (G_GUI_W - table.window.width) / 2,
                editor_y + (G_GUI_H - table.window.height) / 2,
            )
        });
        let form = NativeForm::create(
            &table.window,
            titles_splash_controls(background),
            table.menus,
            resources,
            Lang::English,
            CreateOptions {
                position,
                owner: None,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        let mut splash = Self {
            form,
            background,
            wheel: None,
            gif_error: None,
        };
        match Self::wheel_gif_path(resources) {
            None => {
                splash.gif_error = Some(format!(
                    "{TITLE_WHEEL_GIF} is not available in the resources"
                ));
            }
            Some(path) => match decode_gif_file(&path) {
                Err(error) => {
                    splash.gif_error = Some(format!("{TITLE_WHEEL_GIF} decode failed: {error}"));
                }
                Ok(gif) => {
                    if let Err(error) = splash.install_wheel(&gif, resources) {
                        splash.gif_error = Some(error);
                    }
                }
            },
        }
        splash.form.show();
        Ok(splash)
    }

    /// Decode/composite the wheel frames and create the real `$HGIF01` child
    /// (43312, style 0x5002010E, at (298,425) sized to the GIF).
    fn install_wheel(&mut self, gif: &GifImage, resources: &Resources) -> Result<(), String> {
        if gif.width == 0 || gif.height == 0 {
            return Err("wheel GIF has zero dimensions".to_owned());
        }
        let width =
            i32::try_from(gif.width).map_err(|_| "wheel GIF width is too large".to_owned())?;
        let height =
            i32::try_from(gif.height).map_err(|_| "wheel GIF height is too large".to_owned())?;
        if width > DESATURATION_MAX_EDGE || height > DESATURATION_MAX_EDGE {
            return Err(format!(
                "wheel GIF {width}x{height} exceeds the {DESATURATION_MAX_EDGE}px control limit"
            ));
        }
        let matte = gif.background_rgba.unwrap_or([0, 0, 0]);
        let backdrop =
            load_wheel_backdrop(resources, self.background, gif.width, gif.height, matte);
        let mut rendered = Vec::with_capacity(gif.frames.len());
        for frame in &gif.frames {
            rendered.push(composite_wheel_frame(
                frame, gif.width, gif.height, &backdrop,
            )?);
        }
        let delays_ms: Vec<u32> = gif
            .frames
            .iter()
            .map(|frame| frame.delay_ms.max(TITLE_WHEEL_MIN_DELAY_MS))
            .collect();
        let class = wide("STATIC");
        let title = wide("");
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                TITLE_WHEEL_STYLE,
                TITLE_WHEEL_POS.0,
                TITLE_WHEEL_POS.1,
                width,
                height,
                self.form.hwnd,
                TITLE_WHEEL_CONTROL_ID as usize as HMENU,
                module_instance(),
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowExW failed for the $HGIF01 wheel control".to_owned());
        }
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        let mut playback = match WheelPlayback::new(hwnd, rendered, delays_ms, gif.loop_count) {
            Ok(playback) => Box::new(playback),
            Err(error) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(error);
            }
        };
        playback.start_timer();
        self.wheel = Some(playback);
        Ok(())
    }

    /// `TITLESPLASH()` default (`bigback3.bmp`, INILOAD 55394).
    pub fn default_splash(resources: &Resources) -> Result<Self, String> {
        Self::open(
            TitlesSplashOptions {
                background: TITLE_DEFAULT_BACKGROUND,
                position: None,
            },
            resources,
        )
    }

    /// `TITLESPLASH("bigback4.bmp")` while `source_xml/assets.xml` is missing
    /// (`INILOAD` 55390–55392).
    pub fn extract_splash(resources: &Resources) -> Result<Self, String> {
        Self::open(
            TitlesSplashOptions {
                background: TITLE_EXTRACT_BACKGROUND,
                position: None,
            },
            resources,
        )
    }

    /// Remaining skipped inventory rows of F05. Empty when the animated wheel
    /// (`F05-I0001`, `$HGIF01`) decoded and its control was created; if
    /// `wheel.gif` is missing/corrupt/failed, falls back to the F05 table's
    /// skipped row and [`Self::gif_error`] explains why.
    pub fn gif_skipped(&self) -> &'static [SkippedInstance] {
        if self.wheel.is_some() {
            &[]
        } else {
            form_spec(TITLESPLASH_FORM_ID).skipped
        }
    }

    /// Reason the animated wheel is not shown, if any (`wheel.gif` missing or
    /// invalid, or its control could not be created).
    pub fn gif_error(&self) -> Option<&str> {
        self.gif_error.as_deref()
    }

    /// Path of the shipped `res/wheel.gif` if the resources directory is
    /// available.
    pub fn wheel_gif_path(resources: &Resources) -> Option<PathBuf> {
        resources.res_file(TITLE_WHEEL_GIF)
    }

    /// Real `$HGIF01` window handle, or `None` when the wheel is unavailable.
    pub fn wheel_hwnd(&self) -> Option<HWND> {
        self.wheel
            .as_ref()
            .map(|playback| playback.hwnd)
            .filter(|hwnd| !hwnd.is_null())
    }

    /// Currently displayed wheel frame index (`0` when no wheel exists).
    pub fn wheel_frame_index(&self) -> usize {
        self.wheel
            .as_ref()
            .map_or(0, |playback| playback.frame_index)
    }

    /// Number of decoded wheel frames (`0` when no wheel exists).
    pub fn wheel_frame_count(&self) -> usize {
        self.wheel
            .as_ref()
            .map_or(0, |playback| playback.frames.len())
    }

    /// Effective per-frame delays in milliseconds (GCE delay clamped to the
    /// original 20 ms minimum).
    pub fn wheel_frame_delays_ms(&self) -> &[u32] {
        self.wheel
            .as_ref()
            .map_or(&[], |playback| playback.delays_ms.as_slice())
    }

    /// Raw GIF loop count (`None` = no loop extension, `Some(0)` = forever).
    pub fn wheel_loop_count(&self) -> Option<u16> {
        self.wheel.as_ref().and_then(|playback| playback.loop_count)
    }

    /// Completed full animation cycles (including the final pass of a finite
    /// animation).
    pub fn wheel_cycles_completed(&self) -> u32 {
        self.wheel
            .as_ref()
            .map_or(0, |playback| playback.cycles_completed)
    }

    /// Whether playback has stopped on the final frame (finite loop count /
    /// single-frame GIF); always `true` when no wheel exists.
    pub fn wheel_finished(&self) -> bool {
        self.wheel.as_ref().is_none_or(|playback| playback.finished)
    }

    /// Whether the wheel control exists and is really visible (also `false`
    /// while the splash itself is hidden).
    pub fn wheel_visible(&self) -> bool {
        self.wheel_hwnd()
            .is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) != 0 })
    }

    /// HBITMAP currently installed on the wheel control (tests/evidence).
    pub fn wheel_bitmap_handle(&self) -> Option<isize> {
        self.wheel
            .as_ref()
            .filter(|playback| !playback.bitmap.is_null())
            .map(|playback| playback.bitmap as isize)
    }

    /// Number of frame bitmaps painted on the control so far (initial frame
    /// included).
    pub fn wheel_paint_count(&self) -> u64 {
        self.wheel.as_ref().map_or(0, |playback| playback.paints)
    }

    /// Whether the `SetTimer` playback callback is currently armed.
    pub fn wheel_timer_active(&self) -> bool {
        self.wheel
            .as_ref()
            .is_some_and(|playback| playback.timer_id != 0)
    }

    /// Timer interval in milliseconds (`0` when no wheel exists).
    pub fn wheel_timer_interval_ms(&self) -> u32 {
        self.wheel
            .as_ref()
            .map_or(0, |playback| playback.timer_interval_ms)
    }

    /// Reference instant of the last `tick`/creation, for deterministic
    /// [`Self::tick`] tests.
    pub fn wheel_last_tick(&self) -> Option<Instant> {
        self.wheel.as_ref().map(|playback| playback.last_tick)
    }

    /// The opaque composited RGBA frame painted for `index` (for tests).
    pub fn wheel_rendered_frame(&self, index: usize) -> Option<&RgbaImage> {
        self.wheel
            .as_ref()
            .and_then(|playback| playback.frames.get(index))
    }

    /// Advance playback by `dt_ms`, respecting per-frame delays and the loop
    /// count; returns `true` when a new frame was painted.
    pub fn advance_wheel(&mut self, dt_ms: u32) -> bool {
        match self.wheel.as_mut() {
            Some(playback) => playback.advance(dt_ms),
            None => false,
        }
    }

    /// Advance playback to the monotonic instant `now` (the `SetTimer`
    /// callback uses `Instant::now()`; tests can pass synthetic instants).
    pub fn tick(&mut self, now: Instant) -> bool {
        match self.wheel.as_mut() {
            Some(playback) => playback.tick(now),
            None => false,
        }
    }

    /// Paint `index` directly on the wheel control and make it current.
    pub fn paint_wheel_frame(&mut self, index: usize) -> bool {
        match self.wheel.as_mut() {
            Some(playback) => playback.paint_frame(index),
            None => false,
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.form.is_visible()
    }

    pub fn show(&self) {
        self.form.show();
    }

    pub fn hide(&self) {
        self.form.hide();
    }

    /// `_GUIDelete($TITLEGUI)` (`_STARTUP` 43081): destroy the splash.
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for TitlesSplash {
    fn drop(&mut self) {
        if let Some(mut playback) = self.wheel.take() {
            playback.shutdown();
        }
    }
}

// ---------------------------------------------------------------------------
// F12/F13 SHOWWAITSPLASH / SHOWWAITSPLASH2 / HIDEWAITSPLASH
// ---------------------------------------------------------------------------

/// The two wait-splash builders sharing `$FORMWAIT`:
/// F12 `SHOWWAITSPLASH` (460×87, topmost) and F13 `SHOWWAITSPLASH2`
/// (443×80, not topmost).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitSplashKind {
    /// F12 `SHOWWAITSPLASH` (52886–52907).
    ShowWaitSplash,
    /// F13 `SHOWWAITSPLASH2` (52908–52930).
    ShowWaitSplash2,
}

impl WaitSplashKind {
    pub const fn form_id(self) -> &'static str {
        match self {
            WaitSplashKind::ShowWaitSplash => SHOWWAITSPLASH_FORM_ID,
            WaitSplashKind::ShowWaitSplash2 => SHOWWAITSPLASH2_FORM_ID,
        }
    }

    /// Top-left offset relative to the editor origin (`$G_GUI_X, $G_GUI_Y`):
    /// F12 = (1600-460)/2, (692-87)/2 - 46 + 120; F13 = (1600-443)/2,
    /// (692-80)/2.
    pub const fn editor_offset(self) -> (i32, i32) {
        match self {
            WaitSplashKind::ShowWaitSplash => ((G_GUI_W - 460) / 2, (G_GUI_H - 87) / 2 - 46 + 120),
            WaitSplashKind::ShowWaitSplash2 => ((G_GUI_W - 443) / 2, (G_GUI_H - 80) / 2),
        }
    }

    /// `WinSetOnTop($FORMWAIT, "", 1)` — only F12 does this (52906).
    pub const fn is_topmost(self) -> bool {
        matches!(self, WaitSplashKind::ShowWaitSplash)
    }
}

/// Options of [`WaitSplash::open`] / [`WaitSplash::show`].
#[derive(Debug, Clone, Copy)]
pub struct WaitSplashOptions<'a> {
    pub kind: WaitSplashKind,
    /// `$SCREEN` prefix of the background picture (default `"wait1"`;
    /// `_STARTUP` passes `"wait2"`, 42991/43035).
    pub screen: &'a str,
    /// UI language selecting the `<screen>_<suffix>.jpg` picture (`ger` for
    /// German, fallback `eng`, 52894–52895).
    pub lang: Lang,
    /// `$PARENT` owner window (in `_STARTUP` the title splash, 42991).
    pub parent: Option<HWND>,
    /// Editor origin (`$G_GUI_X, $G_GUI_Y`); `None` = centred 1600×692 editor
    /// origin on the primary monitor.
    pub position: Option<(i32, i32)>,
}

impl Default for WaitSplashOptions<'_> {
    fn default() -> Self {
        Self {
            kind: WaitSplashKind::ShowWaitSplash,
            screen: WAIT_DEFAULT_SCREEN,
            lang: Lang::English,
            parent: None,
            position: None,
        }
    }
}

/// `<screen>_<lang>.jpg` with fallback to `<screen>_eng.jpg`
/// (`$G_LANG_SUFFIX[0] = "eng"`, 52894–52895 / 52918–52919).
pub fn wait_splash_picture(resources: &Resources, screen: &str, lang: Lang) -> String {
    let localized = format!("{screen}_{}.jpg", lang.suffix());
    if resources.res_file(&localized).is_some() {
        return localized;
    }
    format!("{screen}_eng.jpg")
}

fn build_wait_controls(table: &ExtraFormSpec, picture: &str) -> &'static [ControlSpec] {
    let picture = leak_str(picture);
    let mut specs = table.controls.to_vec();
    for spec in &mut specs {
        if spec.kind == Kind::Pic && spec.var == "$HPIC" {
            spec.image = picture;
        }
    }
    Box::leak(specs.into_boxed_slice())
}

/// F12/F13 control table with the resolved `$HPIC` image applied.
pub fn wait_splash_controls(kind: WaitSplashKind, picture: &str) -> &'static [ControlSpec] {
    build_wait_controls(form_spec(kind.form_id()), picture)
}

/// Process-wide `$FORMWAIT <> 0` guard for [`WaitSplash::show`].
static WAIT_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Native F12/F13 wait splash (`SHOWWAITSPLASH` / `SHOWWAITSPLASH2`).
pub struct WaitSplash {
    pub form: NativeForm,
    pub kind: WaitSplashKind,
    picture: &'static str,
    owns_slot: bool,
}

impl WaitSplash {
    /// Unconditional constructor (creates + shows `$FORMWAIT`; no singleton
    /// check — used by tests and by callers that hold their own `Option`).
    pub fn open(options: WaitSplashOptions<'_>, resources: &Resources) -> Result<Self, String> {
        let table = form_spec(options.kind.form_id());
        let picture = wait_splash_picture(resources, options.screen, options.lang);
        let specs = build_wait_controls(table, &picture);
        let (editor_x, editor_y) = options.position.unwrap_or_else(centered_editor_origin);
        let (dx, dy) = options.kind.editor_offset();
        let owner = options.parent.filter(|parent| !parent.is_null());
        let form = NativeForm::create(
            &table.window,
            specs,
            table.menus,
            resources,
            options.lang,
            CreateOptions {
                position: Some((editor_x + dx, editor_y + dy)),
                owner,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        form.show();
        if options.kind.is_topmost() {
            form.set_topmost(true);
        }
        Ok(Self {
            form,
            kind: options.kind,
            picture: leak_str(&picture),
            owns_slot: false,
        })
    }

    /// `SHOWWAITSPLASH` / `SHOWWAITSPLASH2` with the `$FORMWAIT <> 0` guard:
    /// returns `Ok(None)` while another [`WaitSplash::show`] is open.
    pub fn show(
        options: WaitSplashOptions<'_>,
        resources: &Resources,
    ) -> Result<Option<Self>, String> {
        if WAIT_ACTIVE.swap(true, Ordering::SeqCst) {
            return Ok(None);
        }
        match Self::open(options, resources) {
            Ok(mut splash) => {
                splash.owns_slot = true;
                Ok(Some(splash))
            }
            Err(error) => {
                WAIT_ACTIVE.store(false, Ordering::SeqCst);
                Err(error)
            }
        }
    }

    /// `GUICtrlSetData($ISTATUS, $TEXT)` (e.g. `_STARTUP` 42993).
    pub fn set_status(&self, text: &str) {
        self.form.set_text("$ISTATUS", text);
    }

    /// `GUICtrlSetData($ISTATUS_L, $TEXT)` (e.g. `_STARTUP` 43012).
    pub fn set_left(&self, text: &str) {
        self.form.set_text("$ISTATUS_L", text);
    }

    /// `GUICtrlSetData($ISTATUS_R, $TEXT)` (e.g. `_STARTUP` 43013).
    pub fn set_right(&self, text: &str) {
        self.form.set_text("$ISTATUS_R", text);
    }

    /// `GUICtrlSetData($ISTATUS_R, $CURRENT & "/" & $TOTAL)` (43013).
    pub fn set_progress(&self, current: u32, total: u32) {
        self.set_right(&format!("{current}/{total}"));
    }

    /// Update all three labels at once.
    pub fn set_texts(&self, status: &str, left: &str, right: &str) {
        self.set_status(status);
        self.set_left(left);
        self.set_right(right);
    }

    pub fn status(&self) -> String {
        self.form.text("$ISTATUS")
    }

    pub fn left(&self) -> String {
        self.form.text("$ISTATUS_L")
    }

    pub fn right(&self) -> String {
        self.form.text("$ISTATUS_R")
    }

    /// Resolved `$HPIC` file name (`wait1_eng.jpg`, `wait2_ger.jpg`, …).
    pub fn picture_name(&self) -> &'static str {
        self.picture
    }

    /// `WinSetOnTop($FORMWAIT, "", 1/0)`.
    pub fn set_topmost(&self, topmost: bool) {
        self.form.set_topmost(topmost);
    }

    pub fn is_topmost(&self) -> bool {
        self.form.is_topmost()
    }

    pub fn hwnd(&self) -> HWND {
        self.form.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.form.is_visible()
    }

    pub fn is_alive(&self) -> bool {
        self.form.is_alive()
    }

    /// `GUISetState(@SW_SHOW, $FORMWAIT)` — re-show after [`WaitSplash::hide`].
    pub fn show_window(&self) {
        self.form.show();
    }

    pub fn hide(&self) {
        self.form.hide();
    }

    /// `_GUIDelete($FORMWAIT); $FORMWAIT = 0` — destroys the window and
    /// releases the singleton slot if this instance owns it.
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for WaitSplash {
    fn drop(&mut self) {
        if !self.form.hwnd.is_null() && unsafe { IsWindow(self.form.hwnd) } != 0 {
            unsafe {
                DestroyWindow(self.form.hwnd);
            }
        }
        if self.owns_slot {
            WAIT_ACTIVE.store(false, Ordering::SeqCst);
        }
    }
}

/// `HIDEWAITSPLASH($PARENT)` (52931–52935): `If $FORMWAIT = 0 Then Return;
/// _GUIDelete($FORMWAIT); $FORMWAIT = 0`. Destroys the splash held in `slot`
/// and clears the slot.
pub fn hide_wait_splash(slot: &mut Option<WaitSplash>) {
    if let Some(splash) = slot.take() {
        splash.close();
    }
}

// Keep the unused-import linter honest about `COL_*` constants that document
// the source palette and are re-used by tests.
#[allow(dead_code)]
const _PALETTE_DOC: [i32; 4] = [COL_BACKCOLOR, COL_YELLOW, COL_BACK_DARK, WAIT_DEF_BKCOLOR];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_offsets_match_autoit_formulas() {
        assert_eq!(WaitSplashKind::ShowWaitSplash.editor_offset(), (570, 376));
        assert_eq!(WaitSplashKind::ShowWaitSplash2.editor_offset(), (578, 306));
        assert!(WaitSplashKind::ShowWaitSplash.is_topmost());
        assert!(!WaitSplashKind::ShowWaitSplash2.is_topmost());
        assert_eq!(EMPTY_BACK_DRAW_RECT, Rect::new(0, 40, 1448, 652));
    }

    #[test]
    fn app_mode_branches_and_editor_mapping() {
        assert_eq!(OverlayAppMode::Product.image_name(), "empty_product.jpg");
        assert_eq!(OverlayAppMode::Public.image_name(), "empty_public.jpg");
        assert_eq!(OverlayAppMode::Other.image_name(), "empty_back.jpg");
        assert_eq!(
            OverlayAppMode::from_editor_kind(EditorKind::Docklands),
            OverlayAppMode::Other
        );
        assert_eq!(
            OverlayAppMode::from_editor_kind(EditorKind::Factory),
            OverlayAppMode::Factory
        );
        for (index, mode) in OverlayAppMode::ALL.iter().enumerate() {
            assert_eq!(mode.index(), index);
            assert_eq!(
                unselected_empty_back_instances(*mode).len(),
                6,
                "6 unselected EMPTYBACK branch rows for {}",
                mode.label()
            );
        }
    }
}
