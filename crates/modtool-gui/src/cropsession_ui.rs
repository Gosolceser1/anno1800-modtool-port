//! Native session screenshot crop/replace tool (`CROPSESSIONSHOT`, form
//! `F61`).
//!
//! Source of truth: `_research/autoit/AssetEditor.decoded.au3` 77879–77986.
//! The tool was dead in 5.5 (0 callers) but is ported here to close the
//! 63-form inventory: it captures the session-card region of the screen
//! (`0, 1086/1440×H` to `310/2560×W, +300/1440×H`), resizes the crop to
//! 268×268 and lets the user replace one `<Region>/<layout>.png` preview in
//! `res/Sessions` with it.
//!
//! | AutoIt | Lines | Rust |
//! |---|---|---|
//! | `CROPSESSIONSHOT` | 77879–77986 | [`CropSessionDialog`], [`open_crop_session`] |
//! | process check / `WinActivate("Anno 1800")` | 77881–77884 | inert dead code in 5.5 (0 callers); [`SessionShot::capture_desktop`] captures the configured crop directly, or an image is supplied ([`CropSessionOptions::image`]) |
//! | crop rectangle `1086/1440`, `310/2560`, `300/1440` | 77887–77890 | `modtool_features::worldmap::session_shot_crop` + [`crop_session_shot`] |
//! | screen capture + resize 268×268 + `$APPTEMP\mapshot.bmp` | 77890–77905 | [`SessionShot::capture_desktop`], [`SessionShot::from_source`], `mapshot.bmp` (BMP encoder; always written to `$APPTEMP`, default `<app_dir>/Temp`) |
//! | F61 `$WMSHOTGUI` 870×360 | 77906–77911, 77940–77941 | static F61 table rebuilt with the computed crop/image |
//! | region radios (`Moderate`/`Colony01`/`Arctic`/`Africa`) | 77914–77918, 77952–77971 | `set_region`, `refresh_region` |
//! | `NEWSESSIONFILL` (`*.a7tinfo` minus `<Region>.a7tinfo`, width 300, click row 0) | 77936, 77867–77878 | `worldmap::new_session_fill`, `refresh_region` |
//! | old preview `res/Sessions/<Region>/<layout>.png` (`CONTROLSETIMAGE`) | 77944–77949 | `layout_preview` + PNG decode/resize, RGBA source-over blend over resized `res/bt_empty.bmp` (`_GDIBLENDIMAGESGETBITMAP` 43666–43681, [`blend_preview_images`]), `bt_empty.bmp` fallback |
//! | `$SG__OK` Replace: save 268×268 PNG as `<Region>/<layout>.png` | 77972–77978 | `replace_selected` (PNG encoder) |
//! | `$SG__NO` Cancel / Esc | 77943, 77979–77980 | `cancel`, `handle_event` |
//!
//! # Form `F61`
//!
//! 870×360 layered popup centred on the 1600×692 editor origin (`(365, 166)`
//! offset) and owned by the editor window: `CREATEFRAME` 4 border pictures,
//! "Save screenshot to layout" (16,16,268,24, 11 pt bold), the four region
//! radios (16/157 × 40/64, Moderate checked), "Select layout"
//! (16,104,268,24), `$SG_LLAYOUT` ListView (16,130,268,174, background
//! `$COL_BACKCOLOR`, column width 300), "New preview" (316,16,268,24) +
//! `$SG_PLAYOUT` bitmap button (316,36,268,268), "Old preview to be
//! replaced" (586,16,268,24) + `$SG_PLAYOUTOLD` bitmap button
//! (586,36,268,268), and the bottom buttons `$SG__OK` "Replace"
//! (400,320,100,24, `$COL_GREEN`) / `$SG__NO` "Cancel" (670,320,100,24,
//! `$COL_RED`). The 4 skipped inventory rows (`F61-I0018..I0021`) are the
//! runtime ListView rows from `NEWSESSIONFILL`.
//!
//! # Deliberate deviations / fixed defects
//!
//! 1. **No writes into the shipped tree**: the legacy saved the PNG back into
//!    the read-only `res/sessions/<Region>/`; the port writes into the
//!    configured writable app root ([`CropSessionOptions::save_root`], default
//!    `layout.res_sessions_dir()`) and refuses a target inside
//!    `<workspace>/ModTool_5.5`.
//! 2. **`$SG_CURREGION = "moderate"` initial casing** (77935): the radio
//!    handler compared against `"Moderate"`; the port starts with
//!    `SessionRegion::Moderate` (and `dir_name()` casing) directly.
//! 3. **`_GDIPlus_ImageSaveToFile` formats / preview blending**: the legacy
//!    saved the cropped image as a BMP (`mapshot.bmp`) for the preview and as
//!    PNG bytes into a `.png` file; the port uses the `image` crate (BMP/PNG
//!    encoders) and Catmull-Rom resizing in place of GDI+ high-quality
//!    bicubic. `$SG_PLAYOUT` is a plain
//!    `GUICtrlSetImage($SG_PLAYOUT, $APPTEMP & "mapshot.bmp")` (77937) with
//!    no backdrop blend, so the port installs the resized shot directly. The
//!    old preview uses
//!    `CONTROLSETIMAGE($SG_PLAYOUTOLD, preview, $APPRES & "bt_empty.bmp",
//!    -1, -1, $WMSHOTGUI)` (77948): the old preview PNG is resized to 268×268
//!    and source-over composited over the resized `bt_empty.bmp` backdrop
//!    (`_GDIBLENDIMAGESGETBITMAP` 43666–43681, [`blend_preview_images`]); a
//!    missing/unreadable preview falls back to the `bt_empty.bmp` backdrop
//!    alone. Note `bt_empty.bmp` is 30×21 and scaled to the 268×268 button,
//!    like the source's `ControlGetPos` size.
//! 4. **Capture**: `_SCREENCAPTURE_CAPTURE` is replaced by a GDI `BitBlt` of
//!    the crop rectangle from the desktop DC ([`SessionShot::capture_desktop`]);
//!    embedders/tests can supply an image directly. The source
//!    `ProcessExists("Anno1800.exe")` / `WinActivate("Anno 1800")` guard
//!    (77881–77884) is inert dead code in 5.5: `CROPSESSIONSHOT` has zero
//!    callers (and the `$WMSHOTGUI <> 0` single-instance guard at 77880 is
//!    unreachable too), and the `BitBlt` capture does not require foreground
//!    activation. It is therefore not performed and documented as inert
//!    source code rather than an unported feature.
//! 5. **Silent capture failures**: the legacy returned silently when the
//!    process/capture/resize failed or when `mapshot.bmp` could not be saved
//!    (77905 gates the whole form on the BMP save); the port returns
//!    structured `Err`s (and the blocking helper shows a `message_box`) and
//!    only creates the form after `mapshot.bmp` was written.
//! 6. **Preview bitmaps**: both preview images are installed through
//!    `NativeForm::set_image_rgba` (`BM_SETIMAGE` on the bitmap buttons); the
//!    form tracks the dynamic HBITMAPs and deletes replaced/cleared bitmaps on
//!    replacement and drop.
//! 7. **Esc / Enter / window close**: the legacy loop only handled Esc and
//!    `$SG__NO`; the port also closes on `WM_CLOSE` and accepts Enter as
//!    `$SG__OK` (Replace) when a layout is selected.
//! 8. **Language**: `NEWSESSIONFILL`/`CROPSESSIONSHOT` in the source used
//!    `GT()`/`GUI_TRANSLATE` at creation time (no switch loop); pass `lang`
//!    to `open` (the F61 table carries the EN/DE captions).
//! 9. **ListView row colours / `_GUICtrlListView_ClickItem`**: the first row
//!    is selected with the native `listview_select` helper and the old
//!    preview is refreshed from the selection.
//!
//! # Remaining notes / inert source code
//!
//! * All F61 gaps are closed: the `$SG_PLAYOUTOLD` GDI+ backdrop blend is
//!   reproduced in [`blend_preview_images`], `mapshot.bmp` is always written
//!   to `$APPTEMP` (`temp_dir` override or source default `<app_dir>/Temp`),
//!   and `"Anno 1800"` window activation / `Anno1800.exe` liveness are inert
//!   dead code in 5.5 (deviation 4) rather than an unported feature.
//! * `$APPTEMP` writes share the PNG save guard: `open` refuses `app_dir`,
//!   `res/Sessions`, `save_root` or the resolved temp dir inside
//!   `<workspace>/ModTool_5.5`; otherwise `mapshot.bmp` is written before the
//!   form opens (a failed save returns `Err`, matching the 77905 abort).
//! * `CONTROLSETIMAGE`'s GDI+ HBITMAP alpha conversion differs internally
//!   from the 32bpp DIB used by `set_image_rgba`, but the blended old preview
//!   is opaque after compositing over the opaque `bt_empty.bmp` backdrop.

use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageFormat, Rgba, RgbaImage};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_SETIMAGE, GetSystemMetrics, IsWindow, SendMessageW, SetForegroundWindow,
};

use modtool_features::worldmap::{
    CropRect, SessionRegion, WorldMapLayout, layout_preview, new_session_fill, session_shot_crop,
};

use crate::form::{ControlSpec, Lang, WindowSpec};
use crate::form_data_extra::form as extra_form;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::resources::Resources;

/// Form id in `form_data_extra`.
pub const FORM_ID: &str = "F61";
/// AutoIt entry point.
pub const FORM_FUNCTION: &str = "CROPSESSIONSHOT";
/// Window size (`$GUIW = 870`, `$GUIH = 360`, 77906–77907).
pub const WINDOW_WIDTH: i32 = 870;
/// Window height.
pub const WINDOW_HEIGHT: i32 = 360;
/// `$COL_BACKCOLOR` (38611).
pub const COL_BACK: u32 = 14_340_007;
/// `$COL_GREEN` (38605), `$SG__OK` background.
pub const COL_GREEN: u32 = 10_547_360;
/// `$COL_RED` (38603), `$SG__NO` background.
pub const COL_RED: u32 = 15_769_760;
/// Cropped thumbnail size (`_GDIPlus_ImageResize(..., 268, 268)`, 77897).
pub const PREVIEW_SIZE: u32 = 268;
/// Preview BMP name (`$APPTEMP\mapshot.bmp`, 77905).
pub const MAPSHOT_FILE: &str = "mapshot.bmp";
/// `$APPTEMP` subdirectory below `@ScriptDir`: `@ScriptDir & "\Temp\"`
/// (38544). Used when [`CropSessionOptions::temp_dir`] is `None`.
pub const APP_TEMP_DIR: &str = "Temp";

const COLOR_KEY: u32 = 0x00FF_00FF;
const DIALOG_BG: u32 = 0x00DA_CF_A7;
const G_GUI_W: i32 = 1600;
const G_GUI_H: i32 = 692;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const BN_CLICKED: u16 = 0;
const LVN_ITEMCHANGED: i32 = -101;
const NM_CLICK: i32 = -2;

fn centered_editor_origin() -> (i32, i32) {
    if let Some(origin) = crate::native::editor_origin() {
        return origin;
    }
    let screen_w = unsafe { GetSystemMetrics(0) };
    let screen_h = unsafe { GetSystemMetrics(1) };
    ((screen_w - G_GUI_W) / 2, (screen_h - G_GUI_H) / 2)
}

fn live_parent(parent: HWND) -> Option<HWND> {
    (!parent.is_null() && unsafe { IsWindow(parent) } != 0).then_some(parent)
}

// ---------------------------------------------------------------------------
// Cropping / capture
// ---------------------------------------------------------------------------

/// Crop `source` to the `CROPSESSIONSHOT` desktop rectangle
/// (`session_shot_crop(source.width, source.height)`) and resize the crop to
/// 268×268 (`_GDIPlus_ImageResize(..., 268, 268)`, 77897).
pub fn crop_session_shot(source: &RgbaImage) -> Result<RgbaImage, String> {
    if source.width() == 0 || source.height() == 0 {
        return Err("screenshot source is empty".to_owned());
    }
    let crop = session_shot_crop(f64::from(source.width()), f64::from(source.height()));
    let x0 = crop.left.round().max(0.0) as i64;
    let y0 = crop.top.round().max(0.0) as i64;
    let x1 = (crop.right.round() as i64).clamp(0, i64::from(source.width()));
    let y1 = (crop.bottom.round() as i64).clamp(0, i64::from(source.height()));
    if x1 <= x0 || y1 <= y0 {
        return Err(format!(
            "crop rectangle ({x0},{y0})–({x1},{y1}) is empty for a {}×{} screenshot",
            source.width(),
            source.height()
        ));
    }
    let crop_width = (x1 - x0) as u32;
    let crop_height = (y1 - y0) as u32;
    let cropped =
        image::imageops::crop_imm(source, x0 as u32, y0 as u32, crop_width, crop_height).to_image();
    if cropped.width() == crop.target_width && cropped.height() == crop.target_height {
        return Ok(cropped);
    }
    Ok(image::imageops::resize(
        &cropped,
        crop.target_width,
        crop.target_height,
        image::imageops::FilterType::CatmullRom,
    ))
}

/// A 268×268 session-card thumbnail plus the desktop crop geometry it came
/// from.
#[derive(Debug, Clone)]
pub struct SessionShot {
    /// 268×268 cropped preview.
    pub image: RgbaImage,
    /// Crop geometry computed by `session_shot_crop`.
    pub crop: CropRect,
}

impl SessionShot {
    /// Crop `source` (`_SCREENCAPTURE_CAPTURE` + resize, 77890–77905).
    pub fn from_source(source: &RgbaImage) -> Result<Self, String> {
        let crop = session_shot_crop(f64::from(source.width()), f64::from(source.height()));
        let image = crop_session_shot(source)?;
        Ok(Self { image, crop })
    }

    /// Capture the desktop crop rectangle with GDI `BitBlt` and resize it to
    /// 268×268 (`_SCREENCAPTURE_CAPTURE("", SX, SY, SX+DX, SY+DY, False)`).
    pub fn capture_desktop() -> Result<Self, String> {
        let screen_w = unsafe { GetSystemMetrics(0) };
        let screen_h = unsafe { GetSystemMetrics(1) };
        if screen_w <= 0 || screen_h <= 0 {
            return Err("no desktop dimensions available".to_owned());
        }
        let crop = session_shot_crop(f64::from(screen_w), f64::from(screen_h));
        let x0 = crop.left.round().max(0.0) as i32;
        let y0 = crop.top.round().max(0.0) as i32;
        let x1 = (crop.right.round() as i32).clamp(0, screen_w);
        let y1 = (crop.bottom.round() as i32).clamp(0, screen_h);
        let width = x1 - x0;
        let height = y1 - y0;
        if width <= 0 || height <= 0 {
            return Err(format!(
                "desktop crop ({x0},{y0})–({x1},{y1}) is empty on {screen_w}×{screen_h}"
            ));
        }
        let source = unsafe { capture_desktop_rect(x0, y0, width, height)? };
        let image = if source.width() == crop.target_width && source.height() == crop.target_height
        {
            source
        } else {
            image::imageops::resize(
                &source,
                crop.target_width,
                crop.target_height,
                image::imageops::FilterType::CatmullRom,
            )
        };
        Ok(Self { image, crop })
    }
}

unsafe fn capture_desktop_rect(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<RgbaImage, String> {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("GetDC(NULL) failed".to_owned());
        }
        let result = (|| {
            let memory = CreateCompatibleDC(screen);
            if memory.is_null() {
                return Err("CreateCompatibleDC failed".to_owned());
            }
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            if bitmap.is_null() {
                DeleteDC(memory);
                return Err("CreateCompatibleBitmap failed".to_owned());
            }
            let old = SelectObject(memory, bitmap);
            let blt = BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY);
            if blt == 0 {
                SelectObject(memory, old);
                let _ = DeleteObject(bitmap);
                DeleteDC(memory);
                return Err("BitBlt of the desktop failed".to_owned());
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            let lines = GetDIBits(
                memory,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr() as *mut std::ffi::c_void,
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap);
            DeleteDC(memory);
            if lines == 0 {
                return Err("GetDIBits of the screen capture failed".to_owned());
            }
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            RgbaImage::from_raw(width as u32, height as u32, pixels)
                .ok_or_else(|| "screen capture buffer size mismatch".to_owned())
        })();
        ReleaseDC(std::ptr::null_mut(), screen);
        result
    }
}

/// Resize an RGBA image to 268×268 (`_GDIPLUS_IMAGERESIZE(..., 268, 268)`,
/// 77897 / 43669 / 43672; the `image` crate Catmull-Rom filter stands in for
/// GDI+'s high-quality bicubic).
fn resize_preview(image: &RgbaImage) -> RgbaImage {
    if image.width() == PREVIEW_SIZE && image.height() == PREVIEW_SIZE {
        return image.clone();
    }
    image::imageops::resize(
        image,
        PREVIEW_SIZE,
        PREVIEW_SIZE,
        image::imageops::FilterType::CatmullRom,
    )
}

/// Straight-alpha source-over composite of `front` over `back` (GDI+
/// `DrawImageRect` default `CompositingModeSourceOver`, 43674–43675).
fn composite_over(front: Rgba<u8>, back: Rgba<u8>) -> Rgba<u8> {
    let [sr, sg, sb, sa] = front.0;
    let [br, bg, bb, ba] = back.0;
    let sa_u = u32::from(sa);
    let ba_u = u32::from(ba);
    if sa_u == 0 {
        return back;
    }
    if sa_u == 255 || ba_u == 0 {
        return Rgba([sr, sg, sb, sa]);
    }
    let inverse = 255 - sa_u;
    let out_alpha = sa_u + (ba_u * inverse + 127) / 255;
    let back_weight = (ba_u * inverse + 127) / 255;
    let channel = |front_channel: u8, back_channel: u8| -> u8 {
        let numerator = u32::from(front_channel) * sa_u + u32::from(back_channel) * back_weight;
        ((numerator + out_alpha / 2) / out_alpha).min(255) as u8
    };
    Rgba([
        channel(sr, br),
        channel(sg, bg),
        channel(sb, bb),
        out_alpha.min(255) as u8,
    ])
}

/// `_GDIBLENDIMAGESGETBITMAP($back, $front, 268, 268)` (43666–43681) as used
/// by `CONTROLSETIMAGE($SG_PLAYOUTOLD, <preview png>, res\bt_empty.bmp, -1, -1,
/// $WMSHOTGUI)` (77948): both images are resized to 268×268 and the old
/// preview `front` is drawn over the `back` (`bt_empty.bmp`) backdrop with
/// source-over alpha compositing. The new preview (`$SG_PLAYOUT`) does not
/// use `CONTROLSETIMAGE` in the source (plain `GUICtrlSetImage` at 77937).
pub fn blend_preview_images(front: &RgbaImage, back: &RgbaImage) -> RgbaImage {
    let mut out = resize_preview(back);
    let front = resize_preview(front);
    for (destination, source) in out.pixels_mut().zip(front.pixels()) {
        *destination = composite_over(*source, *destination);
    }
    out
}

/// Decode a preview/backdrop image (PNG or BMP) and resize it to 268×268.
fn decode_preview_image(path: &Path) -> Result<RgbaImage, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?
        .with_guessed_format()
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let decoded = reader
        .decode()
        .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
    Ok(resize_preview(&decoded.to_rgba8()))
}

fn encode_image(path: &Path, image: &RgbaImage, format: ImageFormat) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    image::DynamicImage::ImageRgba8(image.clone())
        .save_with_format(path, format)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

// ---------------------------------------------------------------------------
// Options / result / notices
// ---------------------------------------------------------------------------

/// Parameters of one `CROPSESSIONSHOT` dialog.
#[derive(Debug, Clone)]
pub struct CropSessionOptions {
    /// World-map layout providing `res/Sessions` (writable app root).
    pub layout: WorldMapLayout,
    /// Pre-captured source screenshot; `None` = capture the desktop.
    pub image: Option<RgbaImage>,
    /// `$APPTEMP` override receiving `mapshot.bmp`; `None` uses the source
    /// default `<layout.app_dir()>/Temp` (`$APPTEMP = @ScriptDir & "\Temp\"`,
    /// 38544). `mapshot.bmp` is always written (source only opens F61 when
    /// `_GDIPLUS_IMAGESAVETOFILE` succeeds, 77905).
    pub temp_dir: Option<PathBuf>,
    /// Target root for the replaced `<Region>/<layout>.png` (default
    /// `layout.res_sessions_dir()`).
    pub save_root: Option<PathBuf>,
    /// `$G_GUI_X/$G_GUI_Y` origin; `None` = centred 1600×692 origin.
    pub editor_origin: Option<(i32, i32)>,
}

impl CropSessionOptions {
    /// Options using the layout's sessions directory, the source `$APPTEMP`
    /// default (`<app_dir>/Temp`) and desktop capture.
    pub fn new(layout: WorldMapLayout) -> Self {
        Self {
            layout,
            image: None,
            temp_dir: None,
            save_root: None,
            editor_origin: None,
        }
    }

    /// Supply a pre-captured source screenshot instead of desktop capture.
    pub fn with_image(mut self, image: RgbaImage) -> Self {
        self.image = Some(image);
        self
    }

    /// `$APPTEMP` for `layout`: `@ScriptDir & "\Temp\"` (38544).
    pub fn default_temp_dir(layout: &WorldMapLayout) -> PathBuf {
        layout.app_dir().join(APP_TEMP_DIR)
    }

    /// Effective `$APPTEMP` directory: the explicit [`Self::temp_dir`] override
    /// or the source default `<app_dir>/Temp`.
    pub fn resolved_temp_dir(&self) -> PathBuf {
        self.temp_dir
            .clone()
            .unwrap_or_else(|| Self::default_temp_dir(&self.layout))
    }
}

/// Honest notice emitted by the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropSessionNotice {
    pub error: bool,
    pub text: String,
}

/// Result of one successful Replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CropSessionResult {
    /// Region folder (`Moderate`, `Colony01`, `Arctic`, `Africa`).
    pub region: SessionRegion,
    /// Layout stem (`Layout` ListView row).
    pub layout: String,
    /// Written PNG path (`<save_root>/<Region>/<layout>.png`).
    pub saved_path: PathBuf,
    /// An existing preview PNG was overwritten.
    pub replaced_existing: bool,
    /// Written `$APPTEMP\mapshot.bmp` path (default `<app_dir>/Temp`, or the
    /// [`CropSessionOptions::temp_dir`] override).
    pub preview_bmp: Option<PathBuf>,
}

impl CropSessionResult {
    /// `--dump-report`-style report.
    pub fn report(&self) -> String {
        let mut out = String::new();
        out.push_str("cropsessionshot_ok: true\n");
        out.push_str(&format!(
            "cropsessionshot_region: {}\n",
            self.region.dir_name()
        ));
        out.push_str(&format!("cropsessionshot_layout: {}\n", self.layout));
        out.push_str(&format!(
            "cropsessionshot_saved: {}\n",
            self.saved_path.display()
        ));
        out.push_str(&format!(
            "cropsessionshot_replaced_existing: {}\n",
            self.replaced_existing
        ));
        out.push_str(&format!(
            "cropsessionshot_preview_bmp: {}\n",
            self.preview_bmp
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "none".to_owned())
        ));
        out.push_str(
            "cropsessionshot_window_activation: inert (Anno1800.exe check / WinActivate(\"Anno 1800\") dead code in 5.5, 0 callers; not performed)\n",
        );
        out
    }
}

// ---------------------------------------------------------------------------
// Form F61
// ---------------------------------------------------------------------------

fn region_var(region: SessionRegion) -> &'static str {
    match region {
        SessionRegion::Moderate => "$SG_RADIOOLDWORLD",
        SessionRegion::Colony01 => "$SG_RADIONEWWORLD",
        SessionRegion::Arctic => "$SG_RADIOARCTIC",
        SessionRegion::Africa => "$SG_RADIOAFRICA",
    }
}

fn region_from_var(var: &str) -> Option<SessionRegion> {
    match var {
        "$SG_RADIOOLDWORLD" => Some(SessionRegion::Moderate),
        "$SG_RADIONEWWORLD" => Some(SessionRegion::Colony01),
        "$SG_RADIOARCTIC" => Some(SessionRegion::Arctic),
        "$SG_RADIOAFRICA" => Some(SessionRegion::Africa),
        _ => None,
    }
}

fn cropsession_specs() -> Vec<ControlSpec> {
    let table = extra_form(FORM_ID).expect("F61 registered");
    let mut specs = Vec::with_capacity(table.controls.len());
    for base in table.controls {
        let mut spec = *base;
        // The preview bitmaps are set from the captured/cropped image, never
        // loaded from `res/` by name.
        if spec.var == "$SG_PLAYOUT" || spec.var == "$SG_PLAYOUTOLD" {
            spec.image = "";
        }
        specs.push(spec);
    }
    specs
}

fn path_is_inside(path: &Path, base: &Path) -> bool {
    if let (Ok(path), Ok(base)) = (fs::canonicalize(path), fs::canonicalize(base))
        && path.starts_with(&base)
    {
        return true;
    }
    path.starts_with(base)
}

fn ensure_writable_target(
    resources: &Resources,
    layout: &WorldMapLayout,
    save_root: &Path,
    temp_dir: &Path,
) -> Result<(), String> {
    let Some(root) = &resources.workspace_root else {
        return Ok(());
    };
    let shipped = root.join("ModTool_5.5");
    for path in [
        layout.app_dir(),
        layout.res_sessions_dir().as_path(),
        save_root,
        temp_dir,
    ] {
        if path_is_inside(path, &shipped) {
            return Err(format!(
                "refusing to write into the read-only shipped ModTool tree: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Non-blocking core of the native `CROPSESSIONSHOT` (F61) tool.
pub struct CropSessionDialog {
    /// Live native window.
    pub form: NativeForm,
    /// UI language of the captions.
    pub lang: Lang,
    resources: Resources,
    options: CropSessionOptions,
    save_root: PathBuf,
    /// Cropped 268×268 thumbnail.
    pub shot: SessionShot,
    /// Written `$APPTEMP\mapshot.bmp` path (source default
    /// `<app_dir>/Temp`, override via [`CropSessionOptions::temp_dir`]).
    pub preview_bmp_path: Option<PathBuf>,
    /// Active region radio.
    pub current_region: SessionRegion,
    /// Layout rows for `current_region` (`NEWSESSIONFILL`).
    pub layouts: Vec<String>,
    /// Selected layout stem.
    pub selected_layout: Option<String>,
    /// Path of the old preview PNG for the selected layout.
    pub old_preview_path: Option<PathBuf>,
    /// The old preview PNG existed and was decoded into `$SG_PLAYOUTOLD`.
    pub old_preview_loaded: bool,
    /// A bitmap (PNG or `bt_empty.bmp` fallback) is shown on `$SG_PLAYOUTOLD`.
    pub old_preview_bitmap_set: bool,
    /// The cropped image is shown on `$SG_PLAYOUT`.
    pub new_preview_bitmap_set: bool,
    notices: Vec<CropSessionNotice>,
    parent: HWND,
    /// The dialog finished (replaced or cancelled).
    pub done: bool,
    /// The dialog was cancelled (Cancel/Esc/Close).
    pub cancelled: bool,
    /// Result of a successful Replace.
    pub result: Option<CropSessionResult>,
    last_error: Option<String>,
}

impl CropSessionDialog {
    /// Create the real F61 window with the captured/cropped screenshot.
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        options: &CropSessionOptions,
    ) -> Result<Self, String> {
        let save_root = options
            .save_root
            .clone()
            .unwrap_or_else(|| options.layout.res_sessions_dir());
        let temp_dir = options.resolved_temp_dir();
        ensure_writable_target(resources, &options.layout, &save_root, &temp_dir)?;
        let shot = match &options.image {
            Some(image) => SessionShot::from_source(image)?,
            None => SessionShot::capture_desktop()?,
        };
        // `$APPTEMP & "mapshot.bmp"` (77905): the source only opens F61 when
        // this save succeeds, so a write failure aborts `open`.
        let path = temp_dir.join(MAPSHOT_FILE);
        encode_image(&path, &shot.image, ImageFormat::Bmp)?;
        let preview_bmp_path = Some(path);
        let table = extra_form(FORM_ID).expect("F61 registered");
        let specs: &'static [ControlSpec] = Box::leak(cropsession_specs().into_boxed_slice());
        let window = WindowSpec {
            title: "",
            width: WINDOW_WIDTH,
            height: WINDOW_HEIGHT,
            style: table.window.style,
            exstyle: table.window.exstyle,
            color_key: COLOR_KEY,
            background: DIALOG_BG,
            function: FORM_FUNCTION,
            source_line: 77910,
        };
        let origin = options.editor_origin.unwrap_or_else(centered_editor_origin);
        let position = (
            origin.0 + (G_GUI_W - WINDOW_WIDTH) / 2,
            origin.1 + (G_GUI_H - WINDOW_HEIGHT) / 2,
        );
        let live = live_parent(parent);
        let form = NativeForm::create(
            &window,
            specs,
            &[],
            resources,
            lang,
            CreateOptions {
                position: Some(position),
                owner: live,
                manual_guid: false,
                hidden: true,
                initial_text: &[],
                owner_offset: None,
            },
        )?;
        form.listview_set_column_width("$SG_LLAYOUT", 0, 300); // NEWSESSIONFILL 77876
        let mut dialog = Self {
            form,
            lang,
            resources: resources.clone(),
            options: options.clone(),
            save_root,
            shot,
            preview_bmp_path,
            current_region: SessionRegion::Moderate,
            layouts: Vec::new(),
            selected_layout: None,
            old_preview_path: None,
            old_preview_loaded: false,
            old_preview_bitmap_set: false,
            new_preview_bitmap_set: false,
            notices: Vec::new(),
            parent: live.unwrap_or(std::ptr::null_mut()),
            done: false,
            cancelled: false,
            result: None,
            last_error: None,
        };
        // Initial region `$SG_CURREGION = "moderate"` (77935) — fixed to the
        // canonical `Moderate` enum value.
        dialog.set_region(SessionRegion::Moderate)?;
        // New preview is the cropped screenshot (`mapshot.bmp`).
        dialog.set_new_preview();
        dialog.form.show();
        dialog.form.set_focus_var("$SG_LLAYOUT");
        Ok(dialog)
    }

    fn push_error(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.last_error = Some(text.clone());
        self.notices.push(CropSessionNotice { error: true, text });
    }

    /// Pending notices.
    pub fn notices(&self) -> &[CropSessionNotice] {
        &self.notices
    }

    /// Drain pending notices.
    pub fn take_notices(&mut self) -> Vec<CropSessionNotice> {
        std::mem::take(&mut self.notices)
    }

    /// Last error.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    fn set_new_preview(&mut self) {
        let image = self.shot.image.clone();
        if self.set_button_bitmap("$SG_PLAYOUT", &image) {
            self.new_preview_bitmap_set = true;
        }
    }

    /// `GUICtrlSetImage` / `CONTROLSETIMAGE` equivalent through
    /// [`NativeForm::set_image_rgba`] (`BM_SETIMAGE` on the bitmap button;
    /// offscreen-safe, dynamic bitmaps tracked and deleted by the form).
    fn set_button_bitmap(&self, var: &str, image: &RgbaImage) -> bool {
        self.form.set_image_rgba(var, image)
    }

    /// Clear the button bitmap (`BM_SETIMAGE` 0); the previously tracked
    /// dynamic bitmap is deleted by the form on the next replace/drop.
    fn clear_button_bitmap(&self, var: &str) -> bool {
        let Some(hwnd) = self.form.hwnd_by_var(var) else {
            return false;
        };
        unsafe {
            SendMessageW(hwnd, BM_SETIMAGE, 0, 0);
        }
        true
    }

    /// Select a region radio (click handler, 77952–77971), refresh the layout
    /// list and the old preview.
    pub fn set_region(&mut self, region: SessionRegion) -> Result<(), String> {
        self.current_region = region;
        for candidate in SessionRegion::ALL {
            self.form
                .set_checked(region_var(candidate), candidate == region);
        }
        if !self.done {
            self.refresh_region()?;
        }
        Ok(())
    }

    fn refresh_region(&mut self) -> Result<(), String> {
        let region = self.current_region;
        let layouts = match new_session_fill(&self.options.layout, region) {
            Ok(layouts) => layouts,
            Err(error) => {
                self.push_error(format!("NEWSESSIONFILL failed: {error}"));
                Vec::new()
            }
        };
        self.layouts = layouts;
        self.selected_layout = None;
        self.form.listview_clear("$SG_LLAYOUT");
        for layout in &self.layouts {
            self.form
                .listview_add_row("$SG_LLAYOUT", std::slice::from_ref(layout));
        }
        if self.layouts.is_empty() {
            self.old_preview_path = None;
            self.old_preview_loaded = false;
            self.clear_button_bitmap("$SG_PLAYOUTOLD");
            self.old_preview_bitmap_set = self.show_empty_old_preview();
            return Ok(());
        }
        // NEWSESSIONFILL clicks row 0 (`_GUICtrlListView_ClickItem(..., 0)`).
        self.form.listview_select("$SG_LLAYOUT", 0);
        self.selected_layout = Some(self.layouts[0].clone());
        self.update_old_preview();
        Ok(())
    }

    /// `res/bt_empty.bmp` decoded and resized to 268×268 (the
    /// `CONTROLSETIMAGE` `$G_BACK` backdrop, 43682–43694 / 77948).
    fn old_preview_backdrop(&self) -> Option<RgbaImage> {
        let path = self.resources.res_file("bt_empty.bmp")?;
        decode_preview_image(&path).ok()
    }

    fn show_empty_old_preview(&mut self) -> bool {
        let Some(image) = self.old_preview_backdrop() else {
            return false;
        };
        self.set_button_bitmap("$SG_PLAYOUTOLD", &image)
    }

    fn update_old_preview(&mut self) {
        let Some(layout_name) = self.selected_layout.clone() else {
            self.old_preview_path = None;
            self.old_preview_loaded = false;
            self.old_preview_bitmap_set = false;
            return;
        };
        let preview = match layout_preview(
            &self.options.layout,
            self.current_region,
            Some(&layout_name),
        ) {
            Ok(preview) => preview,
            Err(error) => {
                self.push_error(format!("layout preview failed: {error}"));
                return;
            }
        };
        self.old_preview_path = Some(preview.png.clone());
        if preview.png.is_file() {
            match decode_preview_image(&preview.png) {
                Ok(front) => {
                    // `CONTROLSETIMAGE($SG_PLAYOUTOLD, preview, res\bt_empty.bmp,
                    // -1, -1, $WMSHOTGUI)` (77948): source-over blend of the
                    // old preview over the `bt_empty.bmp` backdrop
                    // (`_GDIBLENDIMAGESGETBITMAP`, 43666–43681).
                    let image = match self.old_preview_backdrop() {
                        Some(back) => blend_preview_images(&front, &back),
                        None => front,
                    };
                    self.old_preview_bitmap_set = self.set_button_bitmap("$SG_PLAYOUTOLD", &image);
                    self.old_preview_loaded = true;
                }
                Err(error) => {
                    self.push_error(error);
                    self.old_preview_loaded = false;
                    self.old_preview_bitmap_set = self.show_empty_old_preview();
                }
            }
        } else {
            self.old_preview_loaded = false;
            self.old_preview_bitmap_set = self.show_empty_old_preview();
        }
    }

    /// Select a ListView row (same as clicking it): updates
    /// `selected_layout` and the old preview.
    pub fn select_layout(&mut self, row: usize) -> bool {
        if row >= self.layouts.len() {
            return false;
        }
        self.form.listview_select("$SG_LLAYOUT", row);
        self.selected_layout = Some(self.layouts[row].clone());
        self.update_old_preview();
        true
    }

    fn selection_changed(&mut self) {
        let row = self.form.listview_selected("$SG_LLAYOUT");
        match row.and_then(|row| self.layouts.get(row).cloned()) {
            Some(layout) => {
                if self.selected_layout.as_deref() != Some(layout.as_str()) {
                    self.selected_layout = Some(layout);
                    self.update_old_preview();
                }
            }
            None => {
                if self.selected_layout.is_some() {
                    self.selected_layout = None;
                    self.update_old_preview();
                }
            }
        }
    }

    /// `$SG__OK` / Replace (77972–77978): save the cropped 268×268 image to
    /// `<save_root>/<Region>/<selected layout>.png`. Returns `Ok(true)` when
    /// the dialog finished; `Ok(false)` when no layout is selected (stays
    /// open, like the source).
    pub fn replace_selected(&mut self) -> Result<bool, String> {
        if self.done {
            return Ok(true);
        }
        let row = self.form.listview_selected("$SG_LLAYOUT");
        let layout = match row {
            Some(row) => {
                let cell = self.form.listview_cell("$SG_LLAYOUT", row, 0);
                if cell.is_empty() {
                    self.selected_layout.clone().unwrap_or_default()
                } else {
                    cell
                }
            }
            None => self.selected_layout.clone().unwrap_or_default(),
        };
        if layout.is_empty() {
            return Ok(false);
        }
        if layout.contains('/')
            || layout.contains('\\')
            || layout.contains(':')
            || layout == "."
            || layout == ".."
        {
            return Err(format!("unsafe layout name {layout:?}"));
        }
        let path = self
            .save_root
            .join(self.current_region.dir_name())
            .join(format!("{layout}.png"));
        let replaced_existing = path.is_file();
        encode_image(&path, &self.shot.image, ImageFormat::Png)?;
        self.result = Some(CropSessionResult {
            region: self.current_region,
            layout,
            saved_path: path,
            replaced_existing,
            preview_bmp: self.preview_bmp_path.clone(),
        });
        self.done = true;
        self.cancelled = false;
        self.last_error = None;
        self.form.hide();
        self.restore_parent();
        Ok(true)
    }

    fn restore_parent(&mut self) {
        if !self.parent.is_null() && unsafe { IsWindow(self.parent) } != 0 {
            unsafe {
                SetForegroundWindow(self.parent);
            }
        }
    }

    /// Close without saving (`$SG__NO`, Esc).
    pub fn cancel(&mut self) {
        if self.done {
            return;
        }
        self.cancelled = true;
        self.done = true;
        self.result = None;
        self.form.hide();
        self.restore_parent();
    }

    /// Feed one native event; returns `true` when done.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        if self.done {
            return true;
        }
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } | UiEvent::Destroyed { window } if window == hwnd => {
                self.cancel();
                true
            }
            UiEvent::Key { vk, .. } => match vk {
                VK_ESCAPE => {
                    self.cancel();
                    true
                }
                VK_RETURN => match self.replace_selected() {
                    Ok(done) => done,
                    Err(error) => {
                        self.push_error(error);
                        false
                    }
                },
                _ => false,
            },
            UiEvent::Command { window, id, code } if window == hwnd => {
                if code != BN_CLICKED {
                    return false;
                }
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                if let Some(region) = region_from_var(var) {
                    if let Err(error) = self.set_region(region) {
                        self.push_error(error);
                    }
                    return false;
                }
                match var {
                    "$SG__OK" => match self.replace_selected() {
                        Ok(done) => done,
                        Err(error) => {
                            self.push_error(error);
                            false
                        }
                    },
                    "$SG__NO" => {
                        self.cancel();
                        true
                    }
                    _ => false,
                }
            }
            UiEvent::Notify { window, id, code } if window == hwnd => {
                if self.form.kind_by_control_id(id) == Some(crate::form::Kind::ListView)
                    && matches!(code as i32, LVN_ITEMCHANGED | NM_CLICK)
                {
                    self.selection_changed();
                }
                false
            }
            _ => false,
        }
    }

    // ---- test helpers ------------------------------------------------

    pub fn test_click(&mut self, var: &str) -> bool {
        let Some(id) = self.form.control_id_for_var(var) else {
            return false;
        };
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Command {
            window: hwnd,
            id,
            code: BN_CLICKED,
        })
    }

    pub fn test_key(&mut self, vk: u32) -> bool {
        let hwnd = self.form.hwnd as isize;
        self.handle_event(UiEvent::Key {
            vk,
            ctrl: false,
            window: hwnd,
        })
    }

    pub fn test_select_layout(&mut self, row: usize) -> bool {
        self.select_layout(row)
    }
}

// ---------------------------------------------------------------------------
// Blocking helper
// ---------------------------------------------------------------------------

/// Blocking modal `CROPSESSIONSHOT` helper: opens F61, pumps messages, shows
/// error notices with native `message_box`s and returns the Replace result
/// (`None` on Cancel/Esc/Close).
pub fn open_crop_session(
    parent: HWND,
    lang: Lang,
    resources: &Resources,
    options: &CropSessionOptions,
) -> Option<CropSessionResult> {
    let mut dialog = match CropSessionDialog::open(parent, lang, resources, options) {
        Ok(dialog) => dialog,
        Err(error) => {
            message_box(
                parent,
                &format!("Could not open the session screenshot tool: {error}"),
                crate::app::APP_TITLE,
                0x10,
            );
            return None;
        }
    };
    loop {
        if !pump_messages(15) {
            dialog.cancel();
            break;
        }
        for event in drain_events() {
            if dialog.handle_event(event) {
                break;
            }
        }
        for notice in dialog.take_notices() {
            message_box(
                parent,
                &notice.text,
                crate::app::APP_TITLE,
                if notice.error { 0x10 } else { 0x40 },
            );
        }
        if dialog.done {
            break;
        }
    }
    for notice in dialog.take_notices() {
        message_box(
            parent,
            &notice.text,
            crate::app::APP_TITLE,
            if notice.error { 0x10 } else { 0x40 },
        );
    }
    let result = dialog.result.take();
    drop(dialog);
    result
}
