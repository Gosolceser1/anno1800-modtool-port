//! Native icon dialogs and icon chooser / icon library UIs (wave 4B).
//!
//! Source: `_research/autoit/AssetEditor.decoded.au3` (5.5; none of these
//! functions changed in 5.55). Line ranges below refer to that file. Every
//! window is built on the generic [`NativeForm`] runtime with real Win32
//! controls; images are decoded/encoded in-process with the `image` crate (and
//! [`modtool_features::icons::topng`] for DDS), never through GDI+/texconv or
//! any external process.
//!
//! | AutoIt function | Lines | Rust entry point |
//! |---|---|---|
//! | `IMPORTIMAGE` | 43415–43633 | [`import_image`], [`import_image_static`], [`ImportImageDialog`], [`ImportImageOptions`], [`ImportImageResult`], [`import_image_specs`] |
//! | `UPDATETRANSPARENCY` | 43634–43644 | [`ImportImageDialog::pick_color_at_image_pixel`], [`ImportImageDialog::save_current`], [`apply_key_transparency`] |
//! | `GETITEMIMAGE` | 43645–43665 | [`get_item_image`], [`plan_item_image`], [`icon_destination_path`], [`IconChooserOptions`], [`ItemImageAction`] |
//! | `UPDATEICON` (data part) | 43721–43740 | [`update_icon`] |
//! | `GUILAYERED` | 58234–58244 | [`gui_layered`], [`layered_specs`], [`LayeredOptions`], [`LayeredWindow`] |
//! | `CREATEWINDOW` (`$MODE = 0`) | 67704–67722 | frame pictures inside [`layered_specs`] / [`icon_chooser_specs`] |
//! | `GUICTRLPNG` | 58246–58267 | `compose_icon_button` / `set_cell` bitmap blending (`back_factory.bmp` + front image) |
//! | `ICONCHOOSERDRAW` | 58268–58296 | [`IconChooserState::draw_cells`] |
//! | `ICUPDATEARR` | 58297–58302 | [`IconChooserState::refresh_entries`], [`list_icon_entries`] |
//! | `ICONCHOOSERLOOP` | 58303–58344 | [`IconChooserState::handle_event`], [`create_icon_chooser_gui`] |
//! | `CREATEICONCHOOSERGUI` | 58345–58369 | [`IconChooserState::open`], [`open_icon_chooser`], [`icon_chooser_specs`] |
//! | `GENICONLIB` menu trigger | 52234–52237 | [`select_and_generate_icon_library`], [`generate_icon_library_with_resources`], [`generate_icon_library_with_options`], [`icon_library_directory`], [`select_icon_library_directory`] |
//! | `GENICONLIB` | 43150–43177 | [`generate_icon_library_with_options`] (`generate_icon_library_with_progress`, F38 overlay, `GenIconOptions`/`GenIconStage`) |
//! | `_PROGRESSON` / `_PROGRESSSET` / `_PROGRESSOFF` (GENICONLIB) | 43152 / 43156 / 43175 / 43176 → 63160–63245 | [`ProgressOverlay`] (`ProgressKind::Main`, 460×87 topmost) driven by the backend `(processed, total)` callback |
//! | `ICONFORID` (UI helper) | 44885–44891 | [`icon_for_item`] (delegates to `modtool_features::icons::IconLibrary::icon_for_id`) |
//!
//! The icon backend is `modtool_features::icons` (`IconLibrary`, `icon_for_id`,
//! `icon_path`, `generate_icon_library`, `topng`, `scan_object_io`,
//! `decode_dds_png`); translations use [`crate::form::translate`] (the shipped
//! `trans_ger.xml` table) and texts use [`crate::texts::GameTexts`] /
//! `modtool_features::translation::{GameTextDictionary, GuiTranslations}`.
//!
//! # Entry points
//!
//! * [`gui_layered`] – `GUILAYERED` helper: frameless 800×640-style popup with
//!   `WS_EX_LAYERED`, magenta colour key `0x00FF00FF`, `CREATEWINDOW` border
//!   pictures and the yellow 20 pt bold title label. Returns a [`LayeredWindow`]
//!   (live [`NativeForm`]) that callers own.
//! * [`import_image`] – blocking `IMPORTIMAGE($NEWIMAGE, $DESTFILE, $MODE)`
//!   helper. `mode = 0` converts to a 128×128 PNG without UI; any other mode
//!   opens the 732×520 "Simple Icon Editor" (`$MODE = 1`), disables `parent`,
//!   pumps messages, and returns `Some(ImportImageResult)` when Save or Cancel
//!   wrote `dest_file` (`None` on Esc/close).
//! * [`get_item_image`] – blocking `GETITEMIMAGE($HWNDFROM)` icon-button
//!   handler. Held Ctrl edits `$CURRENTICON` in the Simple Icon Editor; without
//!   Ctrl an image file is chosen and converted. Returns the new icon path
//!   (`$DESTFILE`, which `UPDATEICON` stores as `$CURRENTICON`) or `None` when
//!   cancelled.
//! * [`create_icon_chooser_gui`] / [`IconChooserState`] – blocking and
//!   non-blocking `CREATEICONCHOOSERGUI` (800×640 layered "Icon Chooser"
//!   with 96 bitmap cells, `..` parent navigation and OK/Cancel). Returns the
//!   chosen full file path as `String` (`None`/`""` on cancel, matching the
//!   AutoIt return).
//! * [`ImportImageDialog`] – non-blocking core (`open` + `handle_event`) of
//!   the Simple Icon Editor with testable pixel/color operations.
//! * [`select_and_generate_icon_library`] – Tools → "Create icon library"
//!   (`DirCreate(@ScriptDir & "\Icons")`, folder picker, `GENICONLIB` inside
//!   the F38 [`ProgressOverlay`] owned by the editor window);
//!   [`generate_icon_library_with_resources`] is the non-interactive core
//!   (same default F38 overlay, no parent) and
//!   [`generate_icon_library_with_options`] exposes the overlay
//!   parent/origin, headless mode and the [`GenIconProgressHook`] test seam.
//!
//! # Deliberate deviations / fixed legacy defects
//!
//! 1. **Color-key byte order** (43582–43603): AutoIt decomposed
//!    `PixelGetColor` as if it were a `COLORREF` (`$CB = low byte`, `$CR = high
//!    byte`) and rebuilt the GDI+ key range byte-swapped with alpha `0x00`.
//!    The port uses plain sRGB `[r, g, b]`; the transparency key matches
//!    pixels whose R/G/B each lie inside `picked ± tolerance` (clamped 0..255).
//!    "Delete" paints the picked color; the preview and `UPDATETRANSPARENCY`
//!    make keyed colors transparent. The magenta half-stroke / GDI+ scratch
//!    bitmap artifact of the original painting loop (43555–43563) is not
//!    reproduced.
//! 2. **`IMPORTIMAGE` painting coordinates**: the original used screen mouse
//!    coordinates `($_X - 4) / 4` and assumed the dialog was at screen origin.
//!    The port maps the cursor relative to the `$IPIC` preview control
//!    (`ScreenToClient`, 512 → 128 scale).
//! 3. **`IMPORTIMAGE` tolerance/pen clamping**: tolerance is clamped to 0..255
//!    (source lines 43521–43522); pen size is additionally clamped to 1..128
//!    (source allowed 0/negative values, which drew nothing or inverted rects).
//! 4. **`IMPORTIMAGE` image formats**: PNG/BMP/JPG are decoded by the `image`
//!    crate and DDS through the pure-Rust `modtool_features::icons::topng`
//!    decode in a temporary folder. TGA/GIF (listed in the source file filter)
//!    are not enabled in the `image` dependency of this crate; selecting one
//!    reports an error instead of silently failing. Output is always PNG
//!    (128×128, resized with a bicubic filter like
//!    `_GDIPlus_ImageResize(..., HighQualityBicubic)`).
//! 5. **`IMPORTIMAGE` keyboard / close**: the original frameless popup had
//!    only Cancel (writes the *original* 128×128 image to `$DESTFILE`!) and
//!    Save (applies the color key with `UPDATETRANSPARENCY` and writes the
//!    edited image). Enter = Save and Esc / window close = cancel *without*
//!    writing (returns `None`) were added; the Cancel button keeps its
//!    original save-original semantics.
//! 6. **Accidental black-key bake**: starting a right-button stroke or
//!    changing tolerance bakes the current key range (source
//!    `UPDATETRANSPARENCY` in the paint loop). Before any color is picked
//!    `$MINCOL/$MAXCOL` were empty (= black), so the original made black
//!    pixels transparent as soon as the stroke started. The port only bakes
//!    once a key range is active; Shift still bakes the previous range before
//!    picking/adjusting ("Hold shift to add colors").
//! 7. **`GUICTRLPNG`**: the original blended a resized `back_factory.bmp`
//!    with the resized front image through GDI+. The port performs the same
//!    alpha-over blend in Rust and uploads a 60×60 DIB to `BM_SETIMAGE`.
//!    Resource names: `back_factory.bmp`, `bt_folder.png` and `bt_folder_up.png`
//!    resolve from the shipped `res/`; `bt_empty.png` (58289) is not shipped
//!    (original defect — the legacy GDI+ front load fails and leaves the plain
//!    backdrop), so empty cells show the `back_factory.bmp` backdrop like the
//!    original.
//! 8. **`ICONCHOOSERDRAW` off-by-one**: `$ICONARR[0] > $BTNCOUNT + $START`
//!    (58277) dropped the last two entries and showed nothing for folders
//!    with one or two entries. The port fills cells `1..=95` with entries
//!    `0..=94` (cell 0 is `..`), so a directory with one file is selectable.
//!    Entries beyond 95 are not shown (the source created 96 buttons, the
//!    `$ARRBTN[256]` surplus was never drawn and had no scrolling).
//! 9. **`ICONCHOOSERLOOP` keyboard/close**: OK and Cancel return `""`
//!    (`None`) like the source; Esc, Enter and window close also cancel
//!    instead of leaving a modal loop running. `$MODE` of
//!    `CREATEICONCHOOSERGUI` is unused in the source and kept as a parameter
//!    for signature parity.
//! 10. **`GUILAYERED` sizing**: the source `GUICreate` coordinates are
//!     honoured directly (`x`/`y` explicit or centred on the 1600×692 main
//!     shell); `CREATEWINDOW` pictures use the requested width/height.
//! 11. **Destination directories and empty `$CURRENTICON`**:
//!     `<modgraphics>/data/modgraphics/icons` and the selected icon-library
//!     folder are created when missing (the original assumed the first existed
//!     and created `Icons` only in the menu handler). Ctrl+click with an empty
//!     `$CURRENTICON` returns no action instead of editing
//!     `<icons>\.png`.
//! 12. **No message boxes**: errors and unsupported formats are returned as
//!     `Result`/`Option` and only the blocking wrappers show a native
//!     `message_box`.
//! 13. **GENICONLIB progress overlay (F38)**: `_PROGRESSON(GT("Creating icon
//!     library..."), "in .\\Icons", -1, -1, $PARENT)` (43152), `_PROGRESSSET`
//!     (43156, 43175) and `_PROGRESSOFF` (43176) are wired through
//!     [`ProgressOverlay`] (`ProgressKind::Main`, 460×87, topmost, parent
//!     disabled): the overlay opens with main text `translate(lang, "Creating
//!     icon library...")` and sub text `"in .\\Icons"`, is owned by the
//!     selected parent (editor window; `None` for the parentless
//!     [`generate_icon_library_with_resources`]), and receives
//!     `(processed, total)` progress from
//!     `modtool_features::icons::generate_icon_library_with_progress`. Percent
//!     is computed as integer `processed * 100 / total` (floored) instead of
//!     AutoIt's floating-point percentage; the final callback `(total, total)`
//!     always sets 100 %, and an empty library's `(0, 0)` maps to 100 %.
//!     `IconLibrary` iterates its ordered dictionary (insertion order) rather
//!     than AutoIt's hash-dictionary key order, so the sequence of 100-key
//!     progress steps is the same cadence but the keys processed at each step
//!     follow insertion order. Overlay creation failure is recorded in
//!     [`GenIconLibraryOutcome::progress_overlay_error`] (the compatibility
//!     wrappers print a warning) and never aborts generation; the overlay is
//!     closed on both success and backend error. `GenIconOptions::show_progress
//!     = false` disables the window; `GenIconOptions::progress_hook` observes
//!     the real overlay at [`GenIconStage::Opened`] / `Updated` / `Closed`.
//!
//! # Not ported / GUI-only
//!
//! * `IMPORTOBJECT` (49386+) bitmap preview and `_GDIPLUS_*` helper details;
//!   `SHOWITEMINFO` (60639, dead in 5.5).
//! * `_CREATEIMAGELIST` thread / `ADDTOIMAGELIST` / `CREATEIMAGELIST` Win32
//!   image lists (the chooser uses real `BS_BITMAP` buttons like
//!   `CREATEICONCHOOSERGUI`, not the editor list-view image list).
//! * Drag-and-drop of image files onto the chooser/editor (never existed in
//!   AutoIt either); native `IFileDialog` is replaced by `GetOpenFileNameW`
//!   and `SHBrowseForFolderW` for file/folder selection.

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    HBITMAP, ReleaseDC, ScreenToClient,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::UDM_SETRANGE32;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetAsyncKeyState, VK_ESCAPE, VK_RBUTTON, VK_RETURN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_SETIMAGE, GetCursorPos, GetWindowRect, PostMessageW, STM_SETIMAGE, SendMessageW,
    SetForegroundWindow, WM_CLOSE,
};

use image::{Rgba, RgbaImage};

use modtool_features::icons::{
    AssetLookups, IconLibrary, IconLibraryReport, generate_icon_library_with_progress, topng,
};
use modtool_features::translation::{GameTextDictionary, GuiTranslations};

use crate::form::{Condition, ControlSpec, FontSpec, Kind, Lang, Rect, WindowSpec, translate};
use crate::form_data_extra;
use crate::infomsg_ui::{ProgressOptions, ProgressOverlay};
use crate::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages, wide,
};
use crate::resources::Resources;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// `$COL_BACKCOLOR` (38611) from the shared AutoIt palette in [`crate::form`].
const COL_BACKCOLOR: i32 = crate::form::COL_BACKCOLOR as i32;
/// `$COL_YELLOW` (38609) from the shared AutoIt palette in [`crate::form`].
const COL_YELLOW: i32 = crate::form::COL_YELLOW as i32;
/// `$G_LVFONT` (38671).
const BOOKMAN: &str = crate::form::G_LVFONT;
/// AutoIt's default dialog face before `GUISetFont` (live dumps: `MS Shell Dlg
/// -11 px`).
const SHELL: &str = crate::form::AUTOIT_DEFAULT_FONT_FACE;
const WINDOW_BG: u32 = crate::form::COL_BACKCOLOR;
/// `_WINAPI_SETLAYEREDWINDOWATTRIBUTES($GUI, 16711935)` – magenta colour key.
pub const MAGENTA_KEY: u32 = crate::form::LAYERED_COLOR_KEY;
const WS_POPUP_STYLE: u32 = 0x8000_0000;
const WS_EX_LAYERED_STYLE: u32 = 0x0008_0000;
const GUI_WS_EX_PARENTDRAG: i32 = 0x0010_0000;
/// `$G_GUI_W` / `$G_GUI_H` of the 1600×692 main shell used for centring.
const MAIN_W: i32 = 1600;
const MAIN_H: i32 = 692;

/// `$WW = 520 + 212` (43435) – Simple Icon Editor width.
pub const IMPORT_IMAGE_WIDTH: i32 = 732;
/// `$WH = 520` (43436).
pub const IMPORT_IMAGE_HEIGHT: i32 = 520;
/// `$IMGSIZE = 512` (43423) – preview control size.
pub const IMPORT_IMAGE_SIZE: u32 = 512;
/// Icon pixel size used by `_GDIPlus_ImageResize(..., 128, 128)` (43417–43420).
pub const IMPORT_IMAGE_PIXELS: u32 = 128;
/// Preview scale factor (`$IMGSIZE / 128`).
pub const IMPORT_IMAGE_SCALE: i32 = 4;

/// `$GUIW = 800` (58346) – Icon Chooser width.
pub const ICON_CHOOSER_WIDTH: i32 = 800;
/// `$GUIH = 640` (58347).
pub const ICON_CHOOSER_HEIGHT: i32 = 640;
/// `For $DY = 0 To 7` × `For $DX = 0 To 11` (58271–58272 / 58359–58360).
pub const ICON_CHOOSER_ROWS: usize = 8;
pub const ICON_CHOOSER_COLS: usize = 12;
/// `$ARRBTN[256]`, only the first 96 cells are created/drawn.
pub const ICON_CHOOSER_CELLS: usize = 96;
pub const ICON_CHOOSER_CELL_SIZE: i32 = 60;
/// `ICONCHOOSERLOOP(..., $START = 1, ...)` (58368): entry 0 is the `..` cell.
pub const ICON_CHOOSER_START_INDEX: usize = 1;
/// First button position `16 + $DX * 64, 56 + $DY * 64` (58361).
pub const ICON_CHOOSER_X0: i32 = 16;
pub const ICON_CHOOSER_Y0: i32 = 56;
pub const ICON_CHOOSER_STEP: i32 = 64;

const VK_RETURN_U32: u32 = VK_RETURN as u32;
const VK_ESCAPE_U32: u32 = VK_ESCAPE as u32;
/// `BN_CLICKED` / `STN_CLICKED` = 0.
const BN_CLICKED: u16 = 0;
/// `EN_CHANGE` (0x0300).
const EN_CHANGE: u16 = 0x0300;
/// `MB_ICONERROR` for native error notices.
const MB_ICONERROR: u32 = 0x10;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// English/German pair for an AutoIt `GT`/`GUI_TRANSLATE`/`GUI_TRANSLATE` key.
fn pair(key: &str) -> (&'static str, &'static str) {
    (
        leak(translate(Lang::English, key)),
        leak(translate(Lang::German, key)),
    )
}

/// `GuiCreate` with `$WS_POPUP` (optionally `$WS_EX_LAYERED` + colour key).
fn popup_window(
    function: &'static str,
    line: u32,
    width: i32,
    height: i32,
    layered: bool,
) -> WindowSpec {
    WindowSpec {
        title: "",
        width,
        height,
        style: WS_POPUP_STYLE,
        exstyle: if layered { WS_EX_LAYERED_STYLE } else { 0 },
        color_key: if layered { MAGENTA_KEY } else { 0 },
        background: WINDOW_BG,
        function,
        source_line: line,
    }
}

/// Owner + centring options (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2` over the
/// 1600×692 shell); without a parent the window is centred on the monitor.
fn create_options(parent: HWND, width: i32, height: i32) -> CreateOptions {
    if parent.is_null() {
        CreateOptions {
            position: None,
            owner: None,
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: None,
        }
    } else {
        CreateOptions {
            position: None,
            owner: Some(parent),
            manual_guid: false,
            hidden: true,
            initial_text: &[],
            owner_offset: Some(((MAIN_W - width) / 2, (MAIN_H - height) / 2)),
        }
    }
}

fn base_spec(function: &'static str, font: FontSpec) -> ControlSpec {
    ControlSpec {
        instance: "",
        line: 0,
        function,
        kind: Kind::Label,
        var: "",
        text_key: "",
        text_en: "",
        text_de: "",
        rect: Rect::new(0, 0, 0, 0),
        style_value: -1,
        style_expr: "",
        exstyle_value: -1,
        exstyle_expr: "",
        parent: "",
        image: "",
        images: &[],
        dynamic_image: false,
        tooltip_key: "",
        tooltip_en: "",
        tooltip_de: "",
        font,
        fg: -1,
        bg: -3,
        visible: true,
        enabled: true,
        checked: false,
        condition: Condition::None,
        init_kinds: &[],
        init_lines: &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn spec_label(
    instance: &'static str,
    line: u32,
    function: &'static str,
    var: &'static str,
    text: (&'static str, &'static str),
    rect: Rect,
    font: FontSpec,
    fg: i32,
    bg: i32,
) -> ControlSpec {
    ControlSpec {
        instance,
        line,
        function,
        kind: Kind::Label,
        var,
        text_en: text.0,
        text_de: text.1,
        rect,
        font,
        fg,
        bg,
        ..base_spec(function, font)
    }
}

fn spec_pic(
    instance: &'static str,
    line: u32,
    function: &'static str,
    rect: Rect,
    image: &'static str,
    drag: bool,
) -> ControlSpec {
    let font = FontSpec::new(8.5, 400, SHELL);
    ControlSpec {
        instance,
        line,
        function,
        kind: Kind::Pic,
        rect,
        exstyle_value: if drag { GUI_WS_EX_PARENTDRAG } else { -1 },
        image,
        images: &[],
        font,
        ..base_spec(function, font)
    }
}

/// `CREATEWINDOW($GUIW, $GUIH, 0, 0)` (67704–67722): eight border/top pictures
/// with `$GUI_WS_EX_PARENTDRAG` on top of the `$COL_BACKCOLOR` window.
fn create_window_specs(function: &'static str, width: i32, height: i32) -> Vec<ControlSpec> {
    let pics = [
        ("top_clear.bmp", Rect::new(0, 0, width - 50, 40), 67713),
        ("back_w.bmp", Rect::new(0, 40, 4, height - 40), 67714),
        (
            "back_e.bmp",
            Rect::new(width - 4, 40, 4, height - 40),
            67715,
        ),
        ("back_s.bmp", Rect::new(0, height - 4, width, 4), 67716),
        ("back_sw.bmp", Rect::new(0, height - 16, 16, 16), 67717),
        (
            "back_se.bmp",
            Rect::new(width - 16, height - 16, 16, 16),
            67718,
        ),
        ("back_nw.bmp", Rect::new(0, 0, 16, 16), 67719),
        ("back_ne.bmp", Rect::new(width - 16, 0, 16, 16), 67720),
    ];
    let names: [&'static str; 8] = [
        "CW-TOP", "CW-W", "CW-E", "CW-S", "CW-SW", "CW-SE", "CW-NW", "CW-NE",
    ];
    pics.into_iter()
        .enumerate()
        .map(|(index, (image, rect, line))| {
            spec_pic(names[index], line, function, rect, image, true)
        })
        .collect()
}

/// `GUILAYERED($TOP_TEXT, $GUIW, $GUIH, $GUIX, $GUIY, $PARENT)`
/// (58234–58244) control table: the eight `CREATEWINDOW` frame pictures and
/// the title label `(16, 4, $GUIW - 108, 36)` in 20 pt bold yellow with a
/// transparent background (`$COL_YELLOW`, `$GUI_BKCOLOR_TRANSPARENT`).
///
/// `top_text` is translated with [`translate`] for English and German.
pub fn layered_specs(width: i32, height: i32, top_text: &str) -> Vec<ControlSpec> {
    let text = pair(top_text);
    layered_specs_pair(width, height, text)
}

fn layered_specs_pair(
    width: i32,
    height: i32,
    text: (&'static str, &'static str),
) -> Vec<ControlSpec> {
    let mut specs = create_window_specs("CREATEWINDOW", width, height);
    // GUILAYERED 58239–58242:
    // GUICtrlCreateLabel(GUI_TRANSLATE($TOP_TEXT), 16, 4, $GUIW - 108, 36)
    // The source label is anonymous; the synthetic variable `$LBTOP` makes it
    // addressable by the runtime and tests.
    specs.push(spec_label(
        "LAYER-TITLE",
        58239,
        "GUILAYERED",
        "$LBTOP",
        text,
        Rect::new(16, 4, width - 108, 36),
        FontSpec::new(20.0, 800, BOOKMAN),
        COL_YELLOW,
        -2,
    ));
    specs
}

/// Options of [`gui_layered`] (`GUILAYERED` parameters 58234).
#[derive(Debug, Clone, Copy)]
pub struct LayeredOptions<'a> {
    /// `$TOP_TEXT` – English source key translated via `GUI_TRANSLATE`.
    pub top_text: &'a str,
    /// `$GUIW`.
    pub width: i32,
    /// `$GUIH`.
    pub height: i32,
    /// `$GUIX` (`None` = `-1`, centre over the 1600 px shell).
    pub x: Option<i32>,
    /// `$GUIY` (`None` = `-1`, centre over the 692 px shell).
    pub y: Option<i32>,
}

impl<'a> LayeredOptions<'a> {
    /// Defaults for the only source caller (`CREATEICONCHOOSERGUI`,
    /// 58348): 800×640 centred "Icon Chooser".
    pub fn icon_chooser() -> Self {
        Self {
            top_text: "Icon Chooser",
            width: ICON_CHOOSER_WIDTH,
            height: ICON_CHOOSER_HEIGHT,
            x: None,
            y: None,
        }
    }
}

/// Live window returned by [`gui_layered`].
pub struct LayeredWindow {
    /// Created native form (window + `CREATEWINDOW` pictures + title label).
    pub form: NativeForm,
    /// Translated title text displayed in the label.
    pub title: String,
}

/// `GUILAYERED($TOP_TEXT, $GUIW, $GUIH, $GUIX = -1, $GUIY = -1, $PARENT = 0)`
/// (58234–58244).
///
/// Creates a frameless `WS_POPUP | WS_EX_LAYERED` window of the requested
/// size, runs `CREATEWINDOW($GUIW, $GUIH)` (magenta-keyed `$COL_BACKCOLOR`
/// background, eight border pictures), adds the yellow 20 pt bold title label
/// (`$COL_YELLOW`, transparent background) and applies
/// `SetLayeredWindowAttributes(hwnd, 0x00FF00FF, 0, LWA_COLORKEY)` (done by
/// [`NativeForm::create`] from the window spec).
///
/// `x`/`y` default to the source centring formula
/// `$G_GUI_X + ($G_GUI_W - $GUIW) / 2` / `$G_GUI_Y + ($G_GUI_H - $GUIH) / 2`
/// over the 1600×692 shell; explicit values are used as absolute screen
/// coordinates.
pub fn gui_layered(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &LayeredOptions<'_>,
) -> Result<LayeredWindow, String> {
    if options.width <= 0 || options.height <= 0 {
        return Err(format!(
            "GUILAYERED requires a positive size (got {}x{})",
            options.width, options.height
        ));
    }
    let text = pair(options.top_text);
    let specs = layered_specs_pair(options.width, options.height, text);
    let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
    let window = popup_window("GUILAYERED", 58237, options.width, options.height, true);
    let position = if let (Some(x), Some(y)) = (options.x, options.y) {
        Some((x, y))
    } else if !parent.is_null() {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetWindowRect(parent, &mut rect);
        }
        Some((
            options
                .x
                .unwrap_or(rect.left + (MAIN_W - options.width) / 2),
            options
                .y
                .unwrap_or(rect.top + (MAIN_H - options.height) / 2),
        ))
    } else {
        None
    };
    let form = NativeForm::create(
        &window,
        specs,
        &[],
        resources,
        lang,
        CreateOptions {
            position,
            owner: (!parent.is_null()).then_some(parent),
            manual_guid: false,
            hidden: false,
            initial_text: &[],
            owner_offset: None,
        },
    )?;
    Ok(LayeredWindow {
        form,
        title: translate(lang, options.top_text),
    })
}

/// Blocking modal loop shared by the icon dialogs: disables `parent` while
/// open, pumps messages, polls `on_tick` (mouse sampling/painting), feeds
/// [`UiEvent`]s to the dialog, cancels on a close request of the parent and
/// re-posts it after re-enabling, and restores focus afterwards.
trait ModalCore {
    type Output;
    fn form_ref(&self) -> &NativeForm;
    fn process_event(&mut self, event: UiEvent) -> bool;
    fn take_result(&mut self) -> Self::Output;
    fn on_tick(&mut self) {}
    fn take_error(&mut self) -> Option<String> {
        None
    }
}

fn run_modal<D: ModalCore>(mut dialog: D, parent: HWND, modal: bool) -> D::Output {
    let dialog_hwnd = dialog.form_ref().hwnd;
    let has_parent = modal && !parent.is_null();
    if has_parent {
        unsafe {
            EnableWindow(parent, 0);
        }
    }
    let mut parent_close = false;
    let mut finished = false;
    while !finished {
        if !pump_messages(15) {
            break; // WM_QUIT
        }
        dialog.on_tick();
        for event in drain_events() {
            if has_parent && matches!(event, UiEvent::Close { window } if window == parent as isize)
            {
                parent_close = true;
                finished = dialog.process_event(UiEvent::Close {
                    window: dialog_hwnd as isize,
                });
                break;
            }
            if dialog.process_event(event) {
                finished = true;
                break;
            }
        }
        if let Some(error) = dialog.take_error() {
            message_box(parent, &error, "ModTool", MB_ICONERROR);
        }
        if !finished && !dialog.form_ref().is_alive() {
            break;
        }
    }
    let output = dialog.take_result();
    drop(dialog);
    if has_parent {
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
    }
    output
}

// ---------------------------------------------------------------------------
// Image helpers (pure Rust)
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Decode PNG/BMP/JPG through `image`; `.dds` goes through the pure-Rust
/// `modtool_features::icons::topng` converter in a private temporary folder.
pub fn decode_image(path: &Path) -> Result<RgbaImage, String> {
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dds"))
    {
        return decode_dds_image(path);
    }
    decode_raster(path)
}

fn decode_raster(path: &Path) -> Result<RgbaImage, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?
        .with_guessed_format()
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
    Ok(decoded.to_rgba8())
}

fn decode_dds_image(path: &Path) -> Result<RgbaImage, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("modtool-icon-ui-{}-{counter}", std::process::id()));
    fs::create_dir_all(&dir)
        .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    let dds = dir.join("icon.dds");
    let result = (|| {
        fs::write(&dds, &bytes)
            .map_err(|error| format!("cannot write {}: {error}", dds.display()))?;
        let conversions = topng(&dds, false).map_err(|error| error.to_string())?;
        let conversion = conversions
            .first()
            .ok_or_else(|| format!("DDS {} produced no image", path.display()))?;
        decode_raster(&conversion.destination)
    })();
    let _ = fs::remove_dir_all(&dir);
    result
}

fn resize_rgba(
    image: &RgbaImage,
    width: u32,
    height: u32,
    filter: image::imageops::FilterType,
) -> RgbaImage {
    if image.width() == width && image.height() == height {
        return image.clone();
    }
    image::imageops::resize(image, width, height, filter)
}

/// Bicubic resize used for input/background images
/// (`_GDIPlus_ImageResize(..., $GDIP_INTERPOLATIONMODE_HIGHQUALITYBICUBIC)`).
fn resize_bicubic(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    resize_rgba(
        image,
        width,
        height,
        image::imageops::FilterType::CatmullRom,
    )
}

/// Alpha-composite `src` over `dst` in place (same dimensions).
fn alpha_blend_over(dst: &mut RgbaImage, src: &RgbaImage) {
    let (width, height) = dst.dimensions();
    for y in 0..height.min(src.height()) {
        for x in 0..width.min(src.width()) {
            let top = src.get_pixel(x, y).0;
            let sa = top[3] as u32;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                dst.put_pixel(x, y, Rgba([top[0], top[1], top[2], 255]));
                continue;
            }
            let bottom = dst.get_pixel(x, y).0;
            let da = bottom[3] as u32;
            let out_a = sa + (da * (255 - sa) + 127) / 255;
            let blend = |s: u32, d: u32| -> u8 {
                let value = (s * sa + d * da * (255 - sa) / 255 + out_a / 2) / out_a.max(1);
                value.min(255) as u8
            };
            dst.put_pixel(
                x,
                y,
                Rgba([
                    blend(top[0] as u32, bottom[0] as u32),
                    blend(top[1] as u32, bottom[1] as u32),
                    blend(top[2] as u32, bottom[2] as u32),
                    out_a.min(255) as u8,
                ]),
            );
        }
    }
}

fn solid_rgba(width: u32, height: u32, rgb: [u8; 3]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba([rgb[0], rgb[1], rgb[2], 255]))
}

fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    image::DynamicImage::ImageRgba8(image.clone())
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|error| format!("cannot encode PNG: {error}"))?;
    Ok(bytes)
}

fn write_png(image: &RgbaImage, destination: &Path) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    let bytes = encode_png(image)?;
    fs::write(destination, bytes)
        .map_err(|error| format!("cannot write {}: {error}", destination.display()))
}

/// Create a 32-bit top-down DIB section from an RGBA image (same layout as the
/// native form's private bitmap loader).
fn create_hbitmap(image: &RgbaImage) -> Option<HBITMAP> {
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
            biHeight: -(height as i32),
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
            dst[index * 4] = b;
            dst[index * 4 + 1] = g;
            dst[index * 4 + 2] = r;
            dst[index * 4 + 3] = a;
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        Some(bitmap)
    }
}

fn screen_cursor() -> Option<POINT> {
    let mut point: POINT = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetCursorPos(&mut point) };
    (ok != 0).then_some(point)
}

fn shift_down() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT as i32) < 0 }
}

fn right_button_down() -> bool {
    unsafe { GetAsyncKeyState(VK_RBUTTON as i32) < 0 }
}

// ---------------------------------------------------------------------------
// F06 – IMPORTIMAGE (43415–43633) + UPDATETRANSPARENCY (43634–43644)
// ---------------------------------------------------------------------------

/// `IMPORTIMAGE($NEWIMAGE, $DESTFILE, $MODE = 0)` parameters.
#[derive(Debug, Clone, Copy)]
pub struct ImportImageOptions<'a> {
    /// `$NEWIMAGE` – source image (PNG/BMP/JPG/DDS).
    pub new_image: &'a Path,
    /// `$DESTFILE` – output PNG path.
    pub dest_file: &'a Path,
    /// `$MODE`: `0` converts/resizes without a window; any other value opens
    /// the Simple Icon Editor (`$MODE = 1` from `GETITEMIMAGE`'s Ctrl branch).
    pub mode: i32,
    /// Optional override for `res/back_empty.bmp` (tests/temp resources).
    pub background: Option<&'a Path>,
}

impl<'a> ImportImageOptions<'a> {
    /// `IMPORTIMAGE` default `$MODE = 0`.
    pub fn new(new_image: &'a Path, dest_file: &'a Path) -> Self {
        Self {
            new_image,
            dest_file,
            mode: 0,
            background: None,
        }
    }

    /// `$MODE = 1` (interactive Simple Icon Editor).
    pub fn editor(new_image: &'a Path, dest_file: &'a Path) -> Self {
        Self {
            mode: 1,
            ..Self::new(new_image, dest_file)
        }
    }
}

/// Outcome of one `IMPORTIMAGE` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportImageResult {
    /// `$DESTFILE` written by the call.
    pub destination: PathBuf,
    /// `true` when the edited image (Save / `$MODE = 0`) was written, `false`
    /// when Cancel wrote the untouched resized original (`$ORG`).
    pub edited: bool,
    /// Always [`IMPORT_IMAGE_PIXELS`] (128).
    pub width: u32,
    /// Always [`IMPORT_IMAGE_PIXELS`] (128).
    pub height: u32,
}

/// `IMPORTIMAGE` control table (F06, 22 controls): the `form_data_extra`
/// inventory rows with the two `GUICTRLPNG` button bitmaps
/// (`$TB1` = `mb_left.png`, `$TB2` = `mb_right.png`, 43452/43460) filled in.
pub fn import_image_specs() -> Vec<ControlSpec> {
    let Some(form) = form_data_extra::form("F06") else {
        return Vec::new();
    };
    let mut specs = form.controls.to_vec();
    for spec in &mut specs {
        match spec.var {
            "$TB1" => spec.image = "mb_left.png",
            "$TB2" => spec.image = "mb_right.png",
            _ => {}
        }
    }
    specs
}

/// `_GDIPlus_ImageResize($IMG0, 128, 128)` + save (`$MODE = 0`,
/// 43416–43433).
///
/// Decodes `new_image`, resizes it to 128×128 (bicubic; a 128×128 source is
/// kept pixel-exact), writes a PNG to `dest_file` (creating parent
/// directories) and returns the [`ImportImageResult`] with `edited = false`.
pub fn import_image_static(
    new_image: &Path,
    dest_file: &Path,
) -> Result<ImportImageResult, String> {
    let decoded = decode_image(new_image)?;
    let resized = resize_bicubic(&decoded, IMPORT_IMAGE_PIXELS, IMPORT_IMAGE_PIXELS);
    write_png(&resized, dest_file)?;
    Ok(ImportImageResult {
        destination: dest_file.to_path_buf(),
        edited: false,
        width: IMPORT_IMAGE_PIXELS,
        height: IMPORT_IMAGE_PIXELS,
    })
}

/// `UPDATETRANSPARENCY($MINCOL, $MAXCOL, ByRef $IMG)` (43634–43644): pixels
/// whose RGB channels each lie inside the inclusive `[min, max]` box become
/// fully transparent (`[0, 0, 0, 0]`).
pub fn apply_key_transparency(image: &mut RgbaImage, min: [u8; 3], max: [u8; 3]) {
    for pixel in image.pixels_mut() {
        let [r, g, b, _] = pixel.0;
        if in_key_range([r, g, b], min, max) {
            *pixel = Rgba([0, 0, 0, 0]);
        }
    }
}

pub(crate) fn in_key_range(rgb: [u8; 3], min: [u8; 3], max: [u8; 3]) -> bool {
    (min[0]..=max[0]).contains(&rgb[0])
        && (min[1]..=max[1]).contains(&rgb[1])
        && (min[2]..=max[2]).contains(&rgb[2])
}

fn key_range_for(color: [u8; 3], tolerance: i32) -> ([u8; 3], [u8; 3]) {
    let channel = |value: u8| -> (u8, u8) {
        let value = i32::from(value);
        (
            (value - tolerance).clamp(0, 255) as u8,
            (value + tolerance).clamp(0, 255) as u8,
        )
    };
    let (r0, r1) = channel(color[0]);
    let (g0, g1) = channel(color[1]);
    let (b0, b1) = channel(color[2]);
    ([r0, g0, b0], [r1, g1, b1])
}

/// Non-blocking core of the `$MODE <> 0` Simple Icon Editor (43434–43633).
///
/// The state mirrors the AutoIt locals: `original` = `$ORG` (128×128 resized
/// source), `image` = `$IMG` (editable 128×128 result), `background` =
/// `$IMGB` (`back_empty.bmp` resized 128×128), `color` = `$ICOLOR`,
/// `min_color`/`max_color` = `$MINCOL`/`$MAXCOL`, `solid_background` =
/// `$CBIUSEMAGENTA`, `restore_mode` = `$RIRESTORE` (else `$RICLEAR`).
pub struct ImportImageDialog {
    /// Native window + 22 real Win32 controls.
    pub form: NativeForm,
    pub lang: Lang,
    source: PathBuf,
    destination: PathBuf,
    original: RgbaImage,
    image: RgbaImage,
    background: RgbaImage,
    color: [u8; 3],
    min_color: [u8; 3],
    max_color: [u8; 3],
    tolerance: i32,
    pen_size: i32,
    solid_background: bool,
    restore_mode: bool,
    key_active: bool,
    /// Last composed 128×128 preview (`$HDRAWIMG` scratch concept).
    preview: RgbaImage,
    preview_bitmap: isize,
    last_sample: Option<u32>,
    cursor_pixel: Option<(u32, u32)>,
    painting: bool,
    error: Option<String>,
    /// `$BTISAVE` or `$BTICLOSE` wrote the destination.
    pub done: bool,
    /// `$BTISAVE` (edited image saved) vs `$BTICLOSE` (original saved).
    pub accepted: bool,
    result: Option<ImportImageResult>,
}

impl ImportImageDialog {
    /// Open the Simple Icon Editor (`$MODE = 1`) for `options.new_image` and
    /// `options.dest_file`. The dialog is created hidden, populated with the
    /// resized preview and shown (like `GUISetState(@SW_SHOW)` at 43445).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &ImportImageOptions<'_>,
    ) -> Result<Self, String> {
        let decoded = decode_image(options.new_image)?;
        let original = resize_bicubic(&decoded, IMPORT_IMAGE_PIXELS, IMPORT_IMAGE_PIXELS);
        let image = original.clone();
        let background_path = match options.background {
            Some(path) => path.to_path_buf(),
            None => resources
                .res_file("back_empty.bmp")
                .ok_or_else(|| "res/back_empty.bmp not found".to_owned())?,
        };
        let background_source = decode_raster(&background_path)?;
        let background =
            resize_bicubic(&background_source, IMPORT_IMAGE_PIXELS, IMPORT_IMAGE_PIXELS);

        let Some(extra) = form_data_extra::form("F06") else {
            return Err("F06 IMPORTIMAGE inventory spec not available".to_owned());
        };
        let specs = import_image_specs();
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let form = NativeForm::create(
            &extra.window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, IMPORT_IMAGE_WIDTH, IMPORT_IMAGE_HEIGHT),
        )?;
        // 43467: GUICtrlSetState($RICLEAR, $GUI_CHECKED).
        form.set_checked("$RICLEAR", true);
        // UpDown buddy ranges (the source clamps tolerance manually; pen
        // size is clamped in the port, deviation 3).
        if let Some(pen_updown) = form.hwnd_by_instance("F06-I0017") {
            unsafe {
                SendMessageW(pen_updown, UDM_SETRANGE32, 1, 128);
            }
        }
        if let Some(tol_updown) = form.hwnd_by_instance("F06-I0020") {
            unsafe {
                SendMessageW(tol_updown, UDM_SETRANGE32, 0, 255);
            }
        }
        let mut dialog = Self {
            form,
            lang,
            source: options.new_image.to_path_buf(),
            destination: options.dest_file.to_path_buf(),
            original,
            image,
            background,
            color: [0, 0, 0],
            min_color: [0, 0, 0],
            max_color: [0, 0, 0],
            tolerance: 8,
            pen_size: 4,
            solid_background: false,
            restore_mode: false,
            key_active: false,
            preview: RgbaImage::new(IMPORT_IMAGE_PIXELS, IMPORT_IMAGE_PIXELS),
            preview_bitmap: 0,
            last_sample: None,
            cursor_pixel: None,
            painting: false,
            error: None,
            done: false,
            accepted: false,
            result: None,
        };
        dialog.refresh_preview();
        dialog.form.show();
        Ok(dialog)
    }

    /// `$NEWIMAGE`.
    pub fn source(&self) -> &Path {
        &self.source
    }

    /// `$DESTFILE`.
    pub fn destination(&self) -> &Path {
        &self.destination
    }

    /// `$ORG` – the resized (128×128) original.
    pub fn original_image(&self) -> &RgbaImage {
        &self.original
    }

    /// `$IMG` – the editable 128×128 image.
    pub fn current_image(&self) -> &RgbaImage {
        &self.image
    }

    /// `$IMGB` – `back_empty.bmp` resized to 128×128.
    pub fn background_image(&self) -> &RgbaImage {
        &self.background
    }

    /// Last composed 128×128 preview.
    pub fn preview_image(&self) -> &RgbaImage {
        &self.preview
    }

    /// Preview pixel at the 128×128 image coordinates.
    pub fn preview_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x < IMPORT_IMAGE_PIXELS && y < IMPORT_IMAGE_PIXELS {
            self.preview.get_pixel(x, y).0
        } else {
            [0, 0, 0, 0]
        }
    }

    /// `$ICOLOR` as sRGB.
    pub fn color_rgb(&self) -> [u8; 3] {
        self.color
    }

    /// `$MINCOL` / `$MAXCOL` (inclusive per-channel RGB box).
    pub fn key_range(&self) -> ([u8; 3], [u8; 3]) {
        (self.min_color, self.max_color)
    }

    /// `$BTCHOOSETRANPARENT` (0..255).
    pub fn tolerance(&self) -> i32 {
        self.tolerance
    }

    /// `$BTCHOOSEPENSIZE` (1..128).
    pub fn pen_size(&self) -> i32 {
        self.pen_size
    }

    /// `$CBIUSEMAGENTA`.
    pub fn is_solid_background(&self) -> bool {
        self.solid_background
    }

    /// `$RIRESTORE` (`true`) vs `$RICLEAR` (`false`).
    pub fn is_restore_mode(&self) -> bool {
        self.restore_mode
    }

    /// Final outcome once `done` is true (`$BTISAVE` or `$BTICLOSE`).
    pub fn result(&self) -> Option<ImportImageResult> {
        self.result.clone()
    }

    /// Take the last Save/Cancel write error (shown by the blocking wrapper).
    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    fn recompute_key_range(&mut self) {
        let (min, max) = key_range_for(self.color, self.tolerance);
        self.min_color = min;
        self.max_color = max;
    }

    /// `If ISPRESSED("10") Then UPDATETRANSPARENCY($MINCOL, $MAXCOL, $IMG)`
    /// (43577–43579 / 43613–43615), only once a key range is active
    /// (deviation 6).
    fn bake_current_range(&mut self) {
        if self.key_active {
            apply_key_transparency(&mut self.image, self.min_color, self.max_color);
        }
    }

    /// Compose the 128×128 preview: `$HDRAWIMG` = background (`back_empty` or
    /// solid magenta) with `$IMG` alpha-blended on top; active key-range
    /// pixels are skipped (key colour preview, 43601–43611).
    fn compose_preview(&self) -> RgbaImage {
        let mut canvas = if self.solid_background {
            solid_rgba(IMPORT_IMAGE_PIXELS, IMPORT_IMAGE_PIXELS, [255, 0, 255])
        } else {
            self.background.clone()
        };
        let mut layer = self.image.clone();
        if self.key_active {
            for pixel in layer.pixels_mut() {
                let [r, g, b, _] = pixel.0;
                if in_key_range([r, g, b], self.min_color, self.max_color) {
                    *pixel = Rgba([0, 0, 0, 0]);
                }
            }
        }
        alpha_blend_over(&mut canvas, &layer);
        canvas
    }

    /// Recompute `preview` and redraw `$IPIC` (512×512 nearest-neighbour
    /// upscale of the 128×128 preview).
    pub fn refresh_preview(&mut self) {
        self.preview = self.compose_preview();
        let display = resize_rgba(
            &self.preview,
            IMPORT_IMAGE_SIZE,
            IMPORT_IMAGE_SIZE,
            image::imageops::FilterType::Nearest,
        );
        let Some(hwnd) = self.form.hwnd_by_var("$IPIC") else {
            return;
        };
        let Some(bitmap) = create_hbitmap(&display) else {
            return;
        };
        let old = unsafe { SendMessageW(hwnd, STM_SETIMAGE, 0, bitmap as isize) };
        if old != 0 && old != bitmap as isize {
            unsafe {
                DeleteObject(old as *mut c_void);
            }
        }
        self.preview_bitmap = bitmap as isize;
    }

    /// `$SAMPLE` background (`GUICtrlSetBkColor($SAMPLE, $SCOLOR)`, 43512).
    fn set_sample_color(&mut self, rgb: [u8; 3]) {
        let value = u32::from(rgb[0]) << 16 | u32::from(rgb[1]) << 8 | u32::from(rgb[2]);
        if self.last_sample == Some(value) {
            return;
        }
        self.last_sample = Some(value);
        self.form.set_bk_color_var("$SAMPLE", Some(value));
    }

    /// `$IPIC` case (43576–43615): pick the color under the cursor (sampled
    /// from the displayed preview), optionally bake the previous range when
    /// Shift is held, then rebuild `$MINCOL`/`$MAXCOL` from tolerance and
    /// refresh the preview.
    pub fn pick_color_at_image_pixel(&mut self, x: u32, y: u32, shift: bool) {
        if x >= IMPORT_IMAGE_PIXELS || y >= IMPORT_IMAGE_PIXELS {
            return;
        }
        if shift {
            self.bake_current_range();
        }
        let pixel = self.preview.get_pixel(x, y).0;
        self.color = [pixel[0], pixel[1], pixel[2]];
        self.set_sample_color(self.color);
        self.recompute_key_range();
        self.key_active = true;
        self.refresh_preview();
    }

    /// Set `$ICOLOR` directly (same effect as picking that color in the
    /// preview); `shift` bakes the previous range first.
    pub fn set_picked_color(&mut self, rgb: [u8; 3], shift: bool) {
        if shift {
            self.bake_current_range();
        }
        self.color = rgb;
        self.recompute_key_range();
        self.key_active = true;
        self.refresh_preview();
    }

    /// `$UPDOWN` / tolerance change (43519–43524, 43581–43615): clamp to
    /// 0..255, update the input text, bake the old range on Shift, recompute
    /// `$MINCOL`/`$MAXCOL` and refresh.
    pub fn set_tolerance(&mut self, tolerance: i32, shift: bool) {
        if shift {
            self.bake_current_range();
        }
        self.tolerance = tolerance.clamp(0, 255);
        self.form
            .set_text("$BTCHOOSETRANPARENT", &self.tolerance.to_string());
        self.recompute_key_range();
        self.key_active = true;
        self.refresh_preview();
    }

    /// Pen size input (clamped to 1..128, deviation 3).
    pub fn set_pen_size(&mut self, pen_size: i32) {
        self.pen_size = pen_size.clamp(1, 128);
        self.form
            .set_text("$BTCHOOSEPENSIZE", &self.pen_size.to_string());
    }

    /// `$CBIUSEMAGENTA` (preview background: solid magenta vs `back_empty`).
    pub fn set_solid_background(&mut self, solid: bool) {
        self.solid_background = solid;
        self.form.set_checked("$CBIUSEMAGENTA", solid);
        self.recompute_key_range();
        self.key_active = true;
        self.refresh_preview();
    }

    /// `$RIRESTORE` (`true`) / `$RICLEAR` (`false`).
    pub fn set_restore_mode(&mut self, restore: bool) {
        self.restore_mode = restore;
        self.form.set_checked("$RIRESTORE", restore);
        self.form.set_checked("$RICLEAR", !restore);
    }

    /// Read both UpDown buddy fields from the form; out-of-range tolerance
    /// values are rewritten (43519–43524).
    fn sync_inputs_from_form(&mut self, shift: bool) {
        let pen_text = self.form.text("$BTCHOOSEPENSIZE");
        let pen = pen_text.trim().parse::<i32>().unwrap_or(self.pen_size);
        let pen = pen.clamp(1, 128);
        if pen != self.pen_size || pen_text != pen.to_string() {
            self.pen_size = pen;
            self.form.set_text("$BTCHOOSEPENSIZE", &pen.to_string());
        }
        let tol_text = self.form.text("$BTCHOOSETRANPARENT");
        let raw = tol_text.trim().parse::<i32>().unwrap_or(self.tolerance);
        if shift {
            self.bake_current_range();
        }
        self.tolerance = raw.clamp(0, 255);
        if tol_text != self.tolerance.to_string() {
            self.form
                .set_text("$BTCHOOSETRANPARENT", &self.tolerance.to_string());
        }
        self.recompute_key_range();
        self.key_active = true;
        self.refresh_preview();
    }

    fn fill_rect(image: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, pixel: Rgba<u8>) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(IMPORT_IMAGE_PIXELS as i32);
        let y1 = (y + h).min(IMPORT_IMAGE_PIXELS as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                image.put_pixel(px as u32, py as u32, pixel);
            }
        }
    }

    /// One brush step of the right-button drag loop (43533–43569): two
    /// overlapping rectangles forming the cross-shaped pen.
    ///
    /// * `$RICLEAR` (Delete, default): fills the picked color (`$HBRUSH1`).
    /// * `$RIRESTORE`: copies the pixels of the resized original (`$ORG`).
    pub fn paint_at_image_pixel(&mut self, x: i32, y: i32) {
        let pen = self.pen_size;
        let rects = [
            (x - pen / 4, y - pen / 2, (pen / 2).max(1), pen),
            (x - pen / 2, y - pen / 4, pen, (pen / 2).max(1)),
        ];
        for (rx, ry, rw, rh) in rects {
            if self.restore_mode {
                let x0 = rx.max(0);
                let y0 = ry.max(0);
                let x1 = (rx + rw).min(IMPORT_IMAGE_PIXELS as i32);
                let y1 = (ry + rh).min(IMPORT_IMAGE_PIXELS as i32);
                for py in y0..y1 {
                    for px in x0..x1 {
                        let pixel = *self.original.get_pixel(px as u32, py as u32);
                        self.image.put_pixel(px as u32, py as u32, pixel);
                    }
                }
            } else {
                let [r, g, b] = self.color;
                Self::fill_rect(&mut self.image, rx, ry, rw, rh, Rgba([r, g, b, 255]));
            }
        }
        self.key_active = true;
        self.refresh_preview();
    }

    fn cursor_image_pixel(&self) -> Option<(u32, u32)> {
        let hwnd = self.form.hwnd_by_var("$IPIC")?;
        let mut point = screen_cursor()?;
        let ok = unsafe { ScreenToClient(hwnd, &mut point) };
        if ok == 0 {
            return None;
        }
        if point.x < 0 || point.y < 0 {
            return None;
        }
        let size = IMPORT_IMAGE_SIZE as i32;
        if point.x >= size || point.y >= size {
            return None;
        }
        let x = ((point.x / IMPORT_IMAGE_SCALE) as u32).min(IMPORT_IMAGE_PIXELS - 1);
        let y = ((point.y / IMPORT_IMAGE_SCALE) as u32).min(IMPORT_IMAGE_PIXELS - 1);
        Some((x, y))
    }

    /// Poll the cursor for the blocking loop (43504–43513 hover color,
    /// 43525–43569 right-button painting): updates `$SAMPLE` and paints while
    /// the right mouse button is held over `$IPIC`.
    pub fn poll_pointer(&mut self) {
        let Some((x, y)) = self.cursor_image_pixel() else {
            self.cursor_pixel = None;
            self.painting = false;
            return;
        };
        self.cursor_pixel = Some((x, y));
        let pixel = self.preview.get_pixel(x, y).0;
        self.set_sample_color([pixel[0], pixel[1], pixel[2]]);
        if right_button_down() {
            if !self.painting {
                self.painting = true;
                // 43527: UPDATETRANSPARENCY at stroke start (only with an
                // active key range, deviation 6).
                self.bake_current_range();
            }
            self.paint_at_image_pixel(x as i32, y as i32);
        } else {
            self.painting = false;
        }
    }

    /// `$BTISAVE` (43621–43626): `UPDATETRANSPARENCY($MINCOL, $MAXCOL, $IMG)`
    /// then save `$IMG` to `$DESTFILE`.
    pub fn save_current(&mut self) -> Result<ImportImageResult, String> {
        apply_key_transparency(&mut self.image, self.min_color, self.max_color);
        write_png(&self.image, &self.destination)?;
        let result = ImportImageResult {
            destination: self.destination.clone(),
            edited: true,
            width: IMPORT_IMAGE_PIXELS,
            height: IMPORT_IMAGE_PIXELS,
        };
        self.result = Some(result.clone());
        self.done = true;
        self.accepted = true;
        Ok(result)
    }

    /// `$BTICLOSE` (43616–43620): save `$ORG` (original resized image) to
    /// `$DESTFILE` and close.
    pub fn save_original(&mut self) -> Result<ImportImageResult, String> {
        write_png(&self.original, &self.destination)?;
        let result = ImportImageResult {
            destination: self.destination.clone(),
            edited: false,
            width: IMPORT_IMAGE_PIXELS,
            height: IMPORT_IMAGE_PIXELS,
        };
        self.result = Some(result.clone());
        self.done = true;
        self.accepted = false;
        Ok(result)
    }

    fn cancel_silent(&mut self) {
        self.result = None;
        self.done = true;
        self.accepted = false;
    }

    /// Feed one UI event to the Simple Icon Editor. Returns `true` when the
    /// dialog finished (`result()` holds the outcome; `None` on Esc/close).
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel_silent();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_RETURN_U32 => {
                    if let Err(error) = self.save_current() {
                        self.error = Some(error);
                    }
                    self.done
                }
                VK_ESCAPE_U32 => {
                    self.cancel_silent();
                    true
                }
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                let _ = code;
                match var {
                    "$IPIC" => {
                        let pixel = self.cursor_image_pixel().or(self.cursor_pixel);
                        if let Some((x, y)) = pixel {
                            self.pick_color_at_image_pixel(x, y, shift_down());
                        }
                        false
                    }
                    "$BTCHOOSEPENSIZE" => {
                        if code == EN_CHANGE || code == BN_CLICKED {
                            self.sync_inputs_from_form(shift_down());
                        }
                        false
                    }
                    "$BTCHOOSETRANPARENT" => {
                        if code == EN_CHANGE || code == BN_CLICKED {
                            self.sync_inputs_from_form(shift_down());
                        }
                        false
                    }
                    "$CBIUSEMAGENTA" => {
                        self.solid_background = self.form.is_checked("$CBIUSEMAGENTA");
                        self.recompute_key_range();
                        self.key_active = true;
                        self.refresh_preview();
                        false
                    }
                    "$RIRESTORE" => {
                        self.set_restore_mode(true);
                        false
                    }
                    "$RICLEAR" => {
                        self.set_restore_mode(false);
                        false
                    }
                    "$BTICLOSE" => {
                        if let Err(error) = self.save_original() {
                            self.error = Some(error);
                        }
                        self.done
                    }
                    "$BTISAVE" => {
                        if let Err(error) = self.save_current() {
                            self.error = Some(error);
                        }
                        self.done
                    }
                    _ => false,
                }
            }
            UiEvent::Notify { window, id, .. } if window == hwnd => {
                match self.form.instance_by_control_id(id) {
                    Some("F06-I0017") | Some("F06-I0020") => {
                        self.sync_inputs_from_form(shift_down());
                    }
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }
}

impl ModalCore for ImportImageDialog {
    type Output = Option<ImportImageResult>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<ImportImageResult> {
        self.result.clone()
    }

    fn on_tick(&mut self) {
        self.poll_pointer();
    }

    fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }
}

impl Drop for ImportImageDialog {
    fn drop(&mut self) {
        if self.preview_bitmap != 0 {
            unsafe {
                DeleteObject(self.preview_bitmap as *mut c_void);
            }
            self.preview_bitmap = 0;
        }
    }
}

/// `IMPORTIMAGE($NEWIMAGE, $DESTFILE, $MODE = 0)` (43415–43633).
///
/// * `$MODE = 0`: resize to 128×128 and save to `dest_file` without UI (see
///   [`import_image_static`]); returns `Some(ImportImageResult)` with
///   `edited = false`.
/// * `$MODE = 1` (any non-zero): blocking modal Simple Icon Editor centered
///   over `parent` (732×520, owner `parent`, parent disabled while open).
///   Returns `Some(result)` when Save (`edited = true`) or Cancel
///   (`edited = false`, original written) wrote `dest_file`; `None` when the
///   editor was closed/Escaped or the image could not be loaded (error shown
///   in a native message box).
pub fn import_image(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &ImportImageOptions<'_>,
) -> Option<ImportImageResult> {
    if options.mode == 0 {
        return match import_image_static(options.new_image, options.dest_file) {
            Ok(result) => Some(result),
            Err(error) => {
                message_box(
                    parent,
                    &error,
                    &translate(lang, "Simple Icon Editor"),
                    MB_ICONERROR,
                );
                None
            }
        };
    }
    match ImportImageDialog::open(parent, lang, resources, options) {
        Ok(dialog) => run_modal(dialog, parent, true),
        Err(error) => {
            message_box(
                parent,
                &error,
                &translate(lang, "Simple Icon Editor"),
                MB_ICONERROR,
            );
            None
        }
    }
}

// ---------------------------------------------------------------------------
// GETITEMIMAGE (43645–43665) / UPDATEICON data part (43721–43740)
// ---------------------------------------------------------------------------

/// Options of [`get_item_image`] / [`plan_item_image`] (`GETITEMIMAGE`).
#[derive(Clone, Copy, Default)]
pub struct IconChooserOptions<'a> {
    /// `$CURRENTICON` – icon currently shown on the editor's icon button
    /// (used by the Ctrl+click edit branch).
    pub current_icon: Option<&'a str>,
    /// `ISPRESSED("11")` – Ctrl held while clicking `$BTICON`.
    pub ctrl_pressed: bool,
    /// `$APPGFX` – the ModTool `modgraphics` folder (defaults to
    /// `<modtool_dir>/modgraphics` from [`Resources`]).
    pub modgraphics_dir: Option<&'a Path>,
    /// Injected file-open dialog replacement (returns `None` on cancel);
    /// when omitted, `GetOpenFileNameW` is shown.
    pub pick_file: Option<&'a dyn Fn() -> Option<PathBuf>>,
    /// Override for `res/back_empty.bmp` in the interactive editor.
    pub background: Option<&'a Path>,
}

/// Planned action of `GETITEMIMAGE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemImageAction {
    /// Ctrl held: `IMPORTIMAGE($CURRENTICON, $DESTFILE, 1)` – Simple Icon
    /// Editor on the current icon.
    Edit {
        /// `$CURRENTICON`.
        source: PathBuf,
        /// `$DESTFILE` = `<modgraphics>/data/modgraphics/icons/<stem>.png`.
        destination: PathBuf,
    },
    /// File dialog path: `IMPORTIMAGE($NEWIMAGE, $DESTFILE, 0)`.
    Convert {
        /// Chosen image file.
        source: PathBuf,
        /// `$DESTFILE` = `<modgraphics>/data/modgraphics/icons/<stem>.png`.
        destination: PathBuf,
    },
}

/// `$APPGFX` (`<modtool_dir>/modgraphics`) from [`Resources`].
pub fn resolve_modgraphics_dir(resources: &Resources) -> Option<PathBuf> {
    resources
        .modtool_dir
        .as_ref()
        .map(|dir| dir.join("modgraphics"))
}

/// `$DESTFILE = $APPGFX & "data\modgraphics\icons\" & $FILE & ".png"`
/// (43649/43660): `_PathSplit`'s `$FILE` is the source file stem.
pub fn icon_destination_path(modgraphics_dir: &Path, source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    modgraphics_dir
        .join("data")
        .join("modgraphics")
        .join("icons")
        .join(format!("{stem}.png"))
}

/// `filter` holds pairs of name and pattern, each ended by a zero character.
pub(crate) fn open_image_file_dialog(
    owner: HWND,
    initial_dir: &Path,
    title: &str,
    filter: &str,
) -> Option<PathBuf> {
    let mut file = [0u16; 1024];
    let filter = wide(filter);
    let title_wide = wide(title);
    let dir_text = initial_dir.to_string_lossy().into_owned();
    let dir_wide = wide(&dir_text);
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrInitialDir = if dir_text.is_empty() {
        std::ptr::null()
    } else {
        dir_wide.as_ptr()
    };
    ofn.lpstrTitle = title_wide.as_ptr();
    ofn.Flags =
        OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(file.len());
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

/// Pure planning half of `GETITEMIMAGE($HWNDFROM)` (43645–43665):
///
/// * `ctrl_pressed` (`ISPRESSED("11")`): edit `$CURRENTICON` (returns `None`
///   when no current icon is known);
/// * else: ask [`IconChooserOptions::pick_file`] or the native file dialog
///   (`FileOpenDialog("Choose image", <modgraphics>/data/ui/2kimages/main/3dicons,
///   "Images (*.png;*.bmp;*.jpg;*.tga;*.gif)", $FD_FILEMUSTEXIST, "", $HWNDFROM)`);
///   `None` on cancel.
pub fn plan_item_image(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &IconChooserOptions<'_>,
) -> Option<ItemImageAction> {
    let modgraphics = options
        .modgraphics_dir
        .map(Path::to_path_buf)
        .or_else(|| resolve_modgraphics_dir(resources))?;
    if options.ctrl_pressed {
        let current = options.current_icon.filter(|icon| !icon.is_empty())?;
        let source = PathBuf::from(current);
        let destination = icon_destination_path(&modgraphics, &source);
        return Some(ItemImageAction::Edit {
            source,
            destination,
        });
    }
    let source = match options.pick_file {
        Some(picker) => picker()?,
        None => {
            let initial = modgraphics
                .join("data")
                .join("ui")
                .join("2kimages")
                .join("main")
                .join("3dicons");
            open_image_file_dialog(
                parent,
                &initial,
                &translate(lang, "Choose image"),
                "Images (*.png;*.bmp;*.jpg;*.tga;*.gif)\0*.png;*.bmp;*.jpg;*.tga;*.gif\0\
                 All files (*.*)\0*.*\0",
            )?
        }
    };
    let destination = icon_destination_path(&modgraphics, &source);
    Some(ItemImageAction::Convert {
        source,
        destination,
    })
}

/// `GETITEMIMAGE($HWNDFROM)` (43645–43665).
///
/// * Ctrl held: `IMPORTIMAGE($CURRENTICON, $DESTFILE, 1)` (interactive Simple
///   Icon Editor, output `<modgraphics>/data/modgraphics/icons/<stem>.png`).
/// * Otherwise: choose an image file and run
///   `IMPORTIMAGE($NEWIMAGE, $DESTFILE, 0)` (static 128×128 PNG conversion).
///
/// Returns the new icon path (`$DESTFILE`, assigned to `$CURRENTICON` by
/// `UPDATEICON`) when a file was written, `None` when cancelled or on error.
/// Errors are shown in a native message box.
pub fn get_item_image(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &IconChooserOptions<'_>,
) -> Option<String> {
    let action = plan_item_image(parent, lang, resources, options)?;
    match action {
        ItemImageAction::Convert {
            source,
            destination,
        } => match import_image_static(&source, &destination) {
            Ok(result) => Some(result.destination.to_string_lossy().into_owned()),
            Err(error) => {
                message_box(parent, &error, "ModTool", MB_ICONERROR);
                None
            }
        },
        ItemImageAction::Edit {
            source,
            destination,
        } => {
            let import_options = ImportImageOptions {
                new_image: &source,
                dest_file: &destination,
                mode: 1,
                background: options.background,
            };
            import_image(parent, lang, resources, &import_options)
                .map(|result| result.destination.to_string_lossy().into_owned())
        }
    }
}

/// Data part of `UPDATEICON($NEWIMAGE, $HWNDFROM = 0)` (43721–43740):
/// `$CURRENTICON = StringReplace($NEWIMAGE, "/", "\")`; when `Int($GUID) > 0`
/// `ADDICON($GUID, $CURRENTICON)`. Returns the new `$CURRENTICON` string.
///
/// The bitmap blending into `$BTICON` / tooltip update / `$BTTEMPLATE`
/// refresh are editor-window concerns handled by the callers.
pub fn update_icon(library: &mut IconLibrary, guid: &str, new_image: &Path) -> String {
    let current = new_image.to_string_lossy().replace('/', "\\");
    let numeric = {
        let trimmed = guid.trim();
        let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<i64>().unwrap_or(0)
    };
    if numeric > 0 {
        library.add_icon(guid.trim(), Path::new(&current));
    }
    current
}

/// `ICONFORID($ITEMID)` (44885–44891) for UI callers (icon buttons use
/// `ICONFORID`/`GUICTRLSETPNG` in the editors). Delegates to
/// [`IconLibrary::icon_for_id`].
pub fn icon_for_item(library: &IconLibrary, guid: &str) -> String {
    library.icon_for_id(guid)
}

// ---------------------------------------------------------------------------
// CREATEICONCHOOSERGUI / ICONCHOOSERLOOP / ICONCHOOSERDRAW / ICUPDATEARR
// (58268–58369)
// ---------------------------------------------------------------------------

/// One entry of the icon chooser directory listing (`ICUPDATEARR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconChooserEntry {
    /// Full path (`$BRETURNPATH = True` in `__FILELISTTOARRAY`).
    pub path: PathBuf,
    /// File or folder name.
    pub name: String,
    /// `StringInStr(FileGetAttrib($path), "D")`.
    pub is_dir: bool,
}

/// `ICUPDATEARR()` (58297–58302): immediate subdirectories first, then files,
/// both as full paths and sorted case-insensitively (`_FILELISTTOARRAY(..., "*.*",
/// $FLTA_FOLDERS/$FLTA_FILES, True)`). Missing/unreadable directories yield an
/// empty list (`__FILELISTTOARRAY`'s `[0]`-only empty array).
pub fn list_icon_entries(dir: &Path) -> Vec<IconChooserEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut folders: Vec<IconChooserEntry> = Vec::new();
    let mut files: Vec<IconChooserEntry> = Vec::new();
    for entry in read_dir.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = fs::metadata(&path)
            .map(|meta| meta.is_dir())
            .unwrap_or(false);
        let item = IconChooserEntry { path, name, is_dir };
        if item.is_dir {
            folders.push(item);
        } else {
            files.push(item);
        }
    }
    let sort = |items: &mut Vec<IconChooserEntry>| {
        items.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });
    };
    sort(&mut folders);
    sort(&mut files);
    folders.extend(files);
    folders
}

/// `$APPGFX & "data\ui\2kimages\main\3dicons"` (58366) – initial icon chooser
/// directory (`$ICCURRENTDIR`).
pub fn default_icon_chooser_dir(resources: &Resources) -> Option<PathBuf> {
    resources.modtool_dir.as_ref().map(|dir| {
        dir.join("modgraphics")
            .join("data")
            .join("ui")
            .join("2kimages")
            .join("main")
            .join("3dicons")
    })
}

/// Control variable of icon chooser cell `cell` (`$ARRBTN[cell]`).
pub fn icon_chooser_cell_var(cell: usize) -> String {
    format!("$ICBTN{cell}")
}

/// Control table of `CREATEICONCHOOSERGUI($PARENT, $MODE = 0)` (58345–58369):
///
/// * `GUILAYERED("Icon Chooser", 800, 640)` window frame + title label;
/// * `$__OK` at `(int((800-160)/3), 600, 80, 24)` = `(213, 600, 80, 24)` and
///   `$__CANCEL` at `(int(80 + 2*(800-160)/3), 600, 80, 24)` =
///   `(506, 600, 80, 24)` in 10 pt Bookman with `$COL_BACKCOLOR`;
/// * 96 `BS_BITMAP` buttons (`$ARRBTN[0..95]`) at `(16 + dx*64, 56 + dy*64)`
///   60×60, each with a unique synthetic variable `$ICBTN<n>` and a
///   placeholder tooltip so `ICONCHOOSERDRAW` can update text and tooltip.
pub fn icon_chooser_specs() -> Vec<ControlSpec> {
    let title = pair("Icon Chooser");
    let ok = pair("OK");
    let cancel = pair("Cancel");
    let mut specs = layered_specs_pair(ICON_CHOOSER_WIDTH, ICON_CHOOSER_HEIGHT, title);
    let button_font = FontSpec::new(10.0, 200, BOOKMAN);
    let row_buttons_width = 80;
    let ok_x = (ICON_CHOOSER_WIDTH - 2 * row_buttons_width) / 3;
    let cancel_x = row_buttons_width + 2 * (ICON_CHOOSER_WIDTH - 2 * row_buttons_width) / 3;
    specs.push(ControlSpec {
        instance: "IC-OK",
        line: 58352,
        function: "CREATEICONCHOOSERGUI",
        kind: Kind::Button,
        var: "$__OK",
        text_en: ok.0,
        text_de: ok.1,
        rect: Rect::new(ok_x, ICON_CHOOSER_HEIGHT - 40, row_buttons_width, 24),
        font: button_font,
        bg: COL_BACKCOLOR,
        ..base_spec("CREATEICONCHOOSERGUI", button_font)
    });
    specs.push(ControlSpec {
        instance: "IC-CANCEL",
        line: 58355,
        function: "CREATEICONCHOOSERGUI",
        kind: Kind::Button,
        var: "$__CANCEL",
        text_en: cancel.0,
        text_de: cancel.1,
        rect: Rect::new(cancel_x, ICON_CHOOSER_HEIGHT - 40, row_buttons_width, 24),
        font: button_font,
        bg: COL_BACKCOLOR,
        ..base_spec("CREATEICONCHOOSERGUI", button_font)
    });
    let cell_font = FontSpec::new(8.5, 400, SHELL);
    let mut cell = 0usize;
    for dy in 0..ICON_CHOOSER_ROWS {
        for dx in 0..ICON_CHOOSER_COLS {
            let var: &'static str = leak(format!("$ICBTN{cell}"));
            let instance: &'static str = leak(format!("ICBTN-{cell:03}"));
            specs.push(ControlSpec {
                instance,
                line: 58361,
                function: "CREATEICONCHOOSERGUI",
                kind: Kind::Button,
                var,
                text_en: "",
                text_de: "",
                rect: Rect::new(
                    ICON_CHOOSER_X0 + dx as i32 * ICON_CHOOSER_STEP,
                    ICON_CHOOSER_Y0 + dy as i32 * ICON_CHOOSER_STEP,
                    ICON_CHOOSER_CELL_SIZE,
                    ICON_CHOOSER_CELL_SIZE,
                ),
                style_value: 128, // $BS_BITMAP
                tooltip_en: " ",
                tooltip_de: " ",
                font: cell_font,
                ..base_spec("CREATEICONCHOOSERGUI", cell_font)
            });
            cell += 1;
        }
    }
    specs
}

/// Non-blocking core of `CREATEICONCHOOSERGUI` / `ICONCHOOSERLOOP`
/// (58268–58369): layered 800×640 "Icon Chooser" with 96 bitmap cells.
///
/// Cell 0 is always `..` (`bt_folder_up.png`); cells `1..=95` show entries
/// `0..=94` of [`entries`](Self::entries) (`bt_folder.png` for directories,
/// the image itself blended over `back_factory.bmp` for files, full path as
/// button text and tooltip, `bt_empty.png` / `""` / `""` for empty cells).
/// Clicking a directory navigates into it, clicking a file returns its full
/// path, OK/Cancel/Esc/close cancel (`result() == None`).
pub struct IconChooserState {
    /// Native window (layered popup) with the 107 child controls.
    pub form: NativeForm,
    pub lang: Lang,
    current_dir: PathBuf,
    entries: Vec<IconChooserEntry>,
    resources: Resources,
    background: RgbaImage,
    image_cache: HashMap<PathBuf, RgbaImage>,
    cell_vars: Vec<&'static str>,
    cell_bitmaps: Vec<isize>,
    cell_tooltips: Vec<String>,
    /// Chosen full path (clicked file) or `None`.
    pub result: Option<String>,
    /// Dialog finished (file chosen or cancelled).
    pub done: bool,
    /// A file was chosen (`result` is `Some`).
    pub accepted: bool,
}

impl IconChooserState {
    /// Build and show the Icon Chooser (`CREATEICONCHOOSERGUI`,
    /// 58345–58369). `start_dir` defaults to
    /// [`default_icon_chooser_dir`] (`<modtool>/modgraphics/data/ui/2kimages/
    /// main/3dicons`). The window is drawn before it is shown
    /// (`ICONCHOOSERDRAW` then `GUISetState(@SW_SHOW)`, 58305–58306).
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        start_dir: Option<&Path>,
    ) -> Result<Self, String> {
        let current_dir = start_dir
            .map(Path::to_path_buf)
            .or_else(|| default_icon_chooser_dir(resources))
            .unwrap_or_default();
        let specs = icon_chooser_specs();
        let background = Resources::res_file(resources, "back_factory.bmp")
            .and_then(|path| decode_raster(&path).ok())
            .map(|image| {
                resize_bicubic(
                    &image,
                    ICON_CHOOSER_CELL_SIZE as u32,
                    ICON_CHOOSER_CELL_SIZE as u32,
                )
            })
            .unwrap_or_else(|| {
                solid_rgba(
                    ICON_CHOOSER_CELL_SIZE as u32,
                    ICON_CHOOSER_CELL_SIZE as u32,
                    [64, 64, 64],
                )
            });
        let cell_vars: Vec<&'static str> = specs
            .iter()
            .filter(|spec| spec.var.starts_with("$ICBTN"))
            .map(|spec| spec.var)
            .collect();
        let specs: &'static [ControlSpec] = Box::leak(specs.into_boxed_slice());
        let window = popup_window(
            "GUILAYERED",
            58237,
            ICON_CHOOSER_WIDTH,
            ICON_CHOOSER_HEIGHT,
            true,
        );
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            create_options(parent, ICON_CHOOSER_WIDTH, ICON_CHOOSER_HEIGHT),
        )?;
        let mut state = Self {
            form,
            lang,
            current_dir,
            entries: Vec::new(),
            resources: resources.clone(),
            background,
            image_cache: HashMap::new(),
            cell_vars,
            cell_bitmaps: vec![0; ICON_CHOOSER_CELLS],
            cell_tooltips: vec![String::new(); ICON_CHOOSER_CELLS],
            result: None,
            done: false,
            accepted: false,
        };
        state.refresh_entries();
        state.draw_cells();
        state.form.show();
        Ok(state)
    }

    /// `$ICCURRENTDIR`.
    pub fn current_dir(&self) -> &Path {
        &self.current_dir
    }

    /// Current directory listing (`ICUPDATEARR` result).
    pub fn entries(&self) -> &[IconChooserEntry] {
        &self.entries
    }

    /// `ICUPDATEARR()`: reload [`entries`](Self::entries) from
    /// [`current_dir`](Self::current_dir).
    pub fn refresh_entries(&mut self) {
        self.entries = list_icon_entries(&self.current_dir);
    }

    /// Tooltip currently assigned to a cell (`GUI CtrlSetTip` value).
    pub fn cell_tooltip(&self, cell: usize) -> &str {
        self.cell_tooltips
            .get(cell)
            .map(String::as_str)
            .unwrap_or("")
    }

    fn icon_bitmap(&mut self, front: Option<&Path>) -> RgbaImage {
        let key = front
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("<empty>"));
        if let Some(cached) = self.image_cache.get(&key) {
            return cached.clone();
        }
        let mut composed = self.background.clone();
        if let Some(front) = front {
            if let Ok(decoded) = decode_image(front) {
                let resized = resize_bicubic(
                    &decoded,
                    ICON_CHOOSER_CELL_SIZE as u32,
                    ICON_CHOOSER_CELL_SIZE as u32,
                );
                composed = self.background.clone();
                alpha_blend_over(&mut composed, &resized);
            }
        }
        self.image_cache.insert(key, composed.clone());
        composed
    }

    fn set_cell(&mut self, cell: usize, bitmap: &RgbaImage, text: &str, tooltip: &str) {
        let Some(var) = self.cell_vars.get(cell).copied() else {
            return;
        };
        if let Some(hwnd) = self.form.hwnd_by_var(var) {
            if let Some(hbmp) = create_hbitmap(bitmap) {
                let old = unsafe { SendMessageW(hwnd, BM_SETIMAGE, 0, hbmp as isize) };
                if old != 0 && old != hbmp as isize {
                    unsafe {
                        DeleteObject(old as *mut c_void);
                    }
                }
                if let Some(slot) = self.cell_bitmaps.get_mut(cell) {
                    *slot = hbmp as isize;
                } else {
                    unsafe {
                        DeleteObject(hbmp);
                    }
                }
            }
        }
        self.form.set_text(var, text);
        self.form.update_tip(var, tooltip);
        if let Some(slot) = self.cell_tooltips.get_mut(cell) {
            *slot = tooltip.to_owned();
        }
    }

    /// `ICONCHOOSERDRAW($BTNARR, $ICONARR, $START = 1)` (58268–58296):
    /// fills cell 0 with `..` and cells `1..=95` with the first 95 entries
    /// (folders `bt_folder.png`, files their own image, both over
    /// `back_factory.bmp`), text and tooltip = full path; remaining cells get
    /// `bt_empty.png`, `""` and `""`. Fixes the source off-by-one that hid the
    /// last two entries (deviation 8).
    pub fn draw_cells(&mut self) {
        let entries = self.entries.clone();
        let folder_up = self.resources.res_file("bt_folder_up.png");
        let folder = self.resources.res_file("bt_folder.png");
        // AutoIt asks for `$APPRES & "bt_empty.png"` (58289). The shipped
        // distribution has no `bt_empty.png` (only the 30x21 solid
        // `$COL_BACKCOLOR` `bt_empty.bmp`), so the legacy `GUICTRLPNG` front
        // load fails and the cell shows the resized `back_factory.bmp` backdrop
        // alone — exactly what `icon_bitmap(None)` produces. Keeping the lookup
        // lets an alternative res/ that ships `bt_empty.png` composite it.
        let empty = self.resources.res_file("bt_empty.png");
        let cells = ICON_CHOOSER_CELLS;
        let mut plan: Vec<(usize, RgbaImage, String, String)> = Vec::with_capacity(cells);
        let up_bitmap = self.icon_bitmap(folder_up.as_deref());
        plan.push((0, up_bitmap, "..".to_owned(), "..".to_owned()));
        for cell in 1..cells {
            let index = cell - ICON_CHOOSER_START_INDEX;
            if let Some(entry) = entries.get(index) {
                let front = if entry.is_dir {
                    folder.as_deref()
                } else {
                    Some(entry.path.as_path())
                };
                let bitmap = self.icon_bitmap(front);
                let text = entry.path.to_string_lossy().into_owned();
                plan.push((cell, bitmap, text.clone(), text));
            } else {
                let bitmap = self.icon_bitmap(empty.as_deref());
                plan.push((cell, bitmap, String::new(), String::new()));
            }
        }
        for (cell, bitmap, text, tooltip) in plan {
            self.set_cell(cell, &bitmap, &text, &tooltip);
        }
    }

    /// Navigate to `dir`, reload the listing and redraw the cells.
    pub fn navigate_to(&mut self, dir: &Path) {
        self.current_dir = dir.to_path_buf();
        self.refresh_entries();
        self.draw_cells();
    }

    fn cancel(&mut self) {
        self.result = None;
        self.done = true;
        self.accepted = false;
    }

    /// Activate a cell like `ICONCHOOSERLOOP` (58316–58331). Returns `true`
    /// when a file was chosen (dialog finished).
    pub fn activate_cell(&mut self, cell: usize) -> bool {
        if cell == 0 {
            // 58317–58321: `..` goes to the parent folder (StringLeft up to
            // the last backslash).
            if let Some(parent) = self.current_dir.parent() {
                if !parent.as_os_str().is_empty() {
                    let parent = parent.to_path_buf();
                    self.navigate_to(&parent);
                }
            }
            return false;
        }
        let index = cell - ICON_CHOOSER_START_INDEX;
        let Some(entry) = self.entries.get(index).cloned() else {
            return false;
        };
        if entry.is_dir {
            // 58324–58329: directories are entered, files chosen.
            self.navigate_to(&entry.path);
            false
        } else {
            self.result = Some(entry.path.to_string_lossy().into_owned());
            self.done = true;
            self.accepted = true;
            true
        }
    }

    /// Feed one UI event to the Icon Chooser (58307–58343). Returns `true`
    /// when the dialog finished.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key {
                vk: VK_ESCAPE_U32 | VK_RETURN_U32,
                ..
            } => {
                self.cancel();
                true
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                if code != BN_CLICKED {
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                match var {
                    "$__OK" | "$__CANCEL" => {
                        self.cancel();
                        true
                    }
                    other => match self.cell_vars.iter().position(|var| *var == other) {
                        Some(cell) => self.activate_cell(cell),
                        None => false,
                    },
                }
            }
            _ => false,
        }
    }
}

impl ModalCore for IconChooserState {
    type Output = Option<String>;

    fn form_ref(&self) -> &NativeForm {
        &self.form
    }

    fn process_event(&mut self, event: UiEvent) -> bool {
        self.handle_event(event)
    }

    fn take_result(&mut self) -> Option<String> {
        self.result.take()
    }
}

impl Drop for IconChooserState {
    fn drop(&mut self) {
        for handle in &mut self.cell_bitmaps {
            if *handle != 0 {
                unsafe {
                    DeleteObject(*handle as *mut c_void);
                }
                *handle = 0;
            }
        }
    }
}

/// Open the non-blocking Icon Chooser state (`CREATEICONCHOOSERGUI`).
pub fn open_icon_chooser(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    start_dir: Option<&Path>,
) -> Result<IconChooserState, String> {
    IconChooserState::open(parent, lang, resources, start_dir)
}

/// `CREATEICONCHOOSERGUI($PARENT, $MODE = 0)` (58345–58369), blocking modal
/// wrapper.
///
/// Returns the chosen file's full path (clicking a file), or `None` for OK,
/// Cancel, Esc, close (AutoIt returns `""`). `$MODE` is unused in the source.
pub fn create_icon_chooser_gui(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    mode: i32,
) -> Option<String> {
    let _ = mode;
    match IconChooserState::open(parent, lang, resources, None) {
        Ok(state) => run_modal(state, parent, true),
        Err(error) => {
            message_box(parent, &error, "ModTool", MB_ICONERROR);
            None
        }
    }
}

// ---------------------------------------------------------------------------
// GENICONLIB menu trigger (52234–52237)
// ---------------------------------------------------------------------------

/// `@ScriptDir & "\Icons"` – default icon library root created by the Tools
/// menu handler (52235).
pub fn icon_library_directory(resources: &Resources) -> Option<PathBuf> {
    resources.modtool_dir.as_ref().map(|dir| dir.join("Icons"))
}

/// `FileSelectFolder(GT("Select destination folder"), @ScriptDir & "\Icons",
/// 0, "")` (52236) through `SHBrowseForFolderW`.
pub fn select_icon_library_directory(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
) -> Option<PathBuf> {
    if let Some(dir) = icon_library_directory(resources) {
        let _ = fs::create_dir_all(&dir);
    }
    browse_for_folder(parent, &translate(lang, "Select destination folder"))
}

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: HWND,
    pidl_root: *mut c_void,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: *const c_void,
    lparam: isize,
    image: i32,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(info: *const BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(pointer: *const c_void);
}

fn browse_for_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    let title_wide = wide(title);
    let mut display = [0u16; 260];
    let info = BrowseInfoW {
        hwnd_owner: owner,
        pidl_root: std::ptr::null_mut(),
        display_name: display.as_mut_ptr(),
        title: title_wide.as_ptr(),
        // BIF_RETURNONLYFSDIRS | BIF_EDITBOX | BIF_NEWDIALOGSTYLE
        flags: 0x0001 | 0x0010 | 0x0040,
        callback: std::ptr::null(),
        lparam: 0,
        image: 0,
    };
    let pidl = unsafe { SHBrowseForFolderW(&info) };
    if pidl.is_null() {
        return None;
    }
    let mut path = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path.as_mut_ptr()) };
    unsafe {
        CoTaskMemFree(pidl as *const c_void);
    }
    if ok == 0 {
        return None;
    }
    let len = path
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(path.len());
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&path[..len])))
}

/// Lifecycle stage of the F38 GENICONLIB progress overlay passed to a
/// [`GenIconProgressHook`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenIconStage {
    /// `_PROGRESSON` (43152 → 63160–63186): the overlay window was created
    /// and shown; the parent is disabled while it is open.
    Opened,
    /// `_PROGRESSSET` (43156 / 43175 → 63217–63236): the percentage was
    /// updated from the backend `(processed, total)` callback.
    Updated,
    /// `_PROGRESSOFF` (43176 → 63237–63245): the overlay was hidden and the
    /// parent re-enabled (`ProgressOverlay::is_closed()` is `true`).
    Closed,
}

/// Observer of the real F38 [`ProgressOverlay`] during a `GENICONLIB` run
/// (tests/embedding): called synchronously at [`GenIconStage::Opened`], every
/// [`GenIconStage::Updated`] and [`GenIconStage::Closed`] while the overlay is
/// alive. After [`generate_icon_library_with_options`] returns, the overlay
/// window has been destroyed.
pub type GenIconProgressHook = Box<dyn FnMut(&ProgressOverlay, GenIconStage)>;

/// F38 progress overlay options for [`generate_icon_library_with_options`]
/// (`_PROGRESSON` / `_PROGRESSSET` / `_PROGRESSOFF`, 43152 / 43156 / 43175 /
/// 43176 → 63160–63245).
pub struct GenIconOptions {
    /// `$PARENT` / `GETPARENTGUI()`: owner of the F38 overlay and window
    /// disabled while it is open (`None` = no owner and nothing to disable).
    pub parent: Option<HWND>,
    /// `$G_GUI_X/$G_GUI_Y` origin for the source's default `-1, -1` position
    /// (63162–63163); `None` = centred 1600×692 editor origin.
    pub editor_origin: Option<(i32, i32)>,
    /// Create the real F38 progress overlay (default `true`). `false` runs
    /// headless (no window; the hook is never called).
    pub show_progress: bool,
    /// Observer of the live F38 overlay (`Opened` / `Updated` / `Closed`).
    pub progress_hook: Option<GenIconProgressHook>,
}

impl Default for GenIconOptions {
    fn default() -> Self {
        Self {
            parent: None,
            editor_origin: None,
            show_progress: true,
            progress_hook: None,
        }
    }
}

impl GenIconOptions {
    /// Default options: F38 overlay enabled, no parent, no hook.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set `$PARENT` (overlay owner and disabled window).
    pub fn with_parent(mut self, parent: HWND) -> Self {
        self.parent = Some(parent);
        self
    }

    /// Set the editor origin used for the default F38 position.
    pub fn with_editor_origin(mut self, origin: (i32, i32)) -> Self {
        self.editor_origin = Some(origin);
        self
    }

    /// Enable/disable the real F38 progress overlay (default enabled).
    pub fn with_show_progress(mut self, enabled: bool) -> Self {
        self.show_progress = enabled;
        self
    }

    /// Observe the real F38 overlay (`Opened` / `Updated` / `Closed`).
    pub fn with_progress_hook(
        mut self,
        hook: impl FnMut(&ProgressOverlay, GenIconStage) + 'static,
    ) -> Self {
        self.progress_hook = Some(Box::new(hook));
        self
    }
}

/// Result of [`generate_icon_library_with_options`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenIconLibraryOutcome {
    /// Backend `GENICONLIB` report.
    pub report: IconLibraryReport,
    /// `Some(error)` when the F38 overlay could not be created; generation
    /// still ran and `report` is valid.
    pub progress_overlay_error: Option<String>,
}

/// `_PROGRESSSET(100 * $COUNT / $ODICTICONS.Count)` (43156) and the final
/// `_PROGRESSSET(100)` (43175) as an integer 0..=100 percentage.
fn icon_library_percent(processed: usize, total: usize) -> i32 {
    // Empty dictionary: the backend only emits the final (0, 0) for
    // `_PROGRESSSET(100)` (checked_div(0) -> None -> 100).
    let scaled = processed.min(total).saturating_mul(100);
    scaled.checked_div(total).unwrap_or(100) as i32
}

/// Non-interactive core of the Tools → "Create icon library" action
/// (52234–52237): builds `TEXTFORID`/`GT`/`MODGETTEMPLATE` lookups from
/// [`Resources`] (game texts XML, `local/trans_ger.xml`,
/// `EditorFiles/_tAll`) and runs
/// [`modtool_features::icons::generate_icon_library_with_progress`]
/// (`GENICONLIB`, 43150–43177) into `destination`.
///
/// Keeps the original 4-argument signature and the source default (F38
/// overlay enabled, `parent: None`). Overlay creation failures are logged as a
/// warning and never abort generation. Use
/// [`generate_icon_library_with_options`] to pass the editor `parent`/origin,
/// disable the overlay or observe it with a hook.
pub fn generate_icon_library_with_resources(
    lang: Lang,
    resources: &Resources,
    library: &IconLibrary,
    destination: &Path,
) -> Result<IconLibraryReport, String> {
    generate_icon_library_with_options(
        lang,
        resources,
        library,
        destination,
        GenIconOptions::default(),
    )
    .map(|outcome| {
        if let Some(error) = &outcome.progress_overlay_error {
            eprintln!("warning: GENICONLIB progress overlay could not be created: {error}");
        }
        outcome.report
    })
}

/// [`generate_icon_library_with_resources`] with explicit F38 overlay
/// options (`parent`, `editor_origin`, `show_progress`, `progress_hook`).
///
/// The F38 [`ProgressOverlay`] (`ProgressKind::Main`, 460×87, topmost) is
/// opened before the backend runs (`_PROGRESSON`, 43152 → 63160–63186) with
/// main text `translate(lang, "Creating icon library...")` and sub text
/// `"in .\\Icons"`, driven by the backend's `(processed, total)` callback
/// (`_PROGRESSSET`, 43156 / 43175 → 63217–63236) and closed on both success
/// and error (`_PROGRESSOFF`, 43176 → 63237–63245). Overlay creation failure
/// is recorded in [`GenIconLibraryOutcome::progress_overlay_error`] and
/// generation still runs.
pub fn generate_icon_library_with_options(
    lang: Lang,
    resources: &Resources,
    library: &IconLibrary,
    destination: &Path,
    options: GenIconOptions,
) -> Result<GenIconLibraryOutcome, String> {
    let texts = resources
        .texts_path(lang)
        .and_then(|path| GameTextDictionary::from_game_texts_xml(&path).ok())
        .unwrap_or_default();
    let gui = resources.modtool_dir.as_ref().and_then(|dir| {
        // GUI_TRANSLATE loads `local\trans_<language suffix>.xml` for the
        // current UI language (English has no dictionary in the shipped
        // tree, so GT returns the English source keys).
        GuiTranslations::load(
            &dir.join("local")
                .join(format!("trans_{}.xml", lang.suffix())),
        )
        .ok()
    });
    let t_all = resources
        .editor_files
        .clone()
        .unwrap_or_default()
        .join("_tAll");
    let lookups = AssetLookups {
        texts: &texts,
        translations: gui.as_ref(),
        t_all_dir: &t_all,
    };

    // _PROGRESSON(GT("Creating icon library..."), "in .\Icons", -1, -1,
    // $PARENT) (43152): opened before DirCreate/GENICONLIB. Creation failure
    // is recorded, never fatal.
    let mut hook = options.progress_hook;
    let mut overlay: Option<ProgressOverlay> = None;
    let mut progress_overlay_error = None;
    if options.show_progress {
        let main_text = translate(lang, "Creating icon library...");
        let mut progress = ProgressOptions::main(main_text, r"in .\Icons");
        progress.parent = options.parent;
        progress.editor_origin = options.editor_origin;
        match ProgressOverlay::open(&progress, resources) {
            Ok(opened) => {
                if let Some(hook) = hook.as_mut() {
                    hook(&opened, GenIconStage::Opened);
                }
                overlay = Some(opened);
            }
            Err(error) => progress_overlay_error = Some(error),
        }
    }

    let result = {
        let mut on_progress = |processed: usize, total: usize| {
            let Some(overlay) = overlay.as_mut() else {
                return;
            };
            overlay.set_percent(icon_library_percent(processed, total));
            if let Some(hook) = hook.as_mut() {
                hook(overlay, GenIconStage::Updated);
            }
        };
        generate_icon_library_with_progress(library, destination, &lookups, &mut on_progress)
    };

    // _PROGRESSOFF($PARENT) (43176): close and re-enable the parent on both
    // success and error; the window is destroyed right after the hook.
    if let Some(mut opened) = overlay.take() {
        opened.close();
        if let Some(hook) = hook.as_mut() {
            hook(&opened, GenIconStage::Closed);
        }
        drop(opened);
    }

    result
        .map(|report| GenIconLibraryOutcome {
            report,
            progress_overlay_error,
        })
        .map_err(|error| error.to_string())
}

/// Tools menu handler `$M_DEFICONLIB` (52234–52237):
/// `DirCreate(@ScriptDir & "\Icons")`; `FileSelectFolder(GT("Select
/// destination folder"), @ScriptDir & "\Icons", 0, "")`; if a folder was
/// chosen run `GENICONLIB($DST)` inside the F38 [`ProgressOverlay`] owned by
/// `parent` (editor window). Returns `None` when cancelled or on error (error
/// shown in a message box).
pub fn select_and_generate_icon_library(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    library: &IconLibrary,
) -> Option<IconLibraryReport> {
    let destination = select_icon_library_directory(parent, lang, resources)?;
    let options = GenIconOptions::new().with_parent(parent);
    match generate_icon_library_with_options(lang, resources, library, &destination, options) {
        Ok(outcome) => {
            if let Some(error) = &outcome.progress_overlay_error {
                eprintln!("warning: GENICONLIB progress overlay could not be created: {error}");
            }
            Some(outcome.report)
        }
        Err(error) => {
            message_box(parent, &error, "Icon Library", MB_ICONERROR);
            None
        }
    }
}
