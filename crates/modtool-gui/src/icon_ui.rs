//! Pictures of objects: the "Simple Icon Editor" (`IMPORTIMAGE`, 43415), the
//! click on the big picture (`GETITEMIMAGE`, 43645) and "Create icon library"
//! (`GENICONLIB`, 43150).
//!
//! Differences from the original:
//! * The transparent colour is compared per channel; the original swapped the
//!   colour bytes (43582).
//! * Painting follows the preview wherever the window is; the original assumed
//!   the top left corner of the screen.
//! * Black pixels stay when a stroke starts before a colour was chosen.
//! * Escape closes the editor without writing; Cancel writes the unchanged
//!   picture, like the original.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Controls::UDM_SETRANGE32;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetAsyncKeyState, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, PostMessageW, SendMessageW, SetForegroundWindow, WM_CLOSE,
};

use image::{Rgba, RgbaImage};

use modtool_features::icons::{
    AssetLookups, IconLibrary, IconLibraryReport, generate_icon_library_with_progress, topng,
};
use modtool_features::translation::GuiTranslations;

use crate::editor_tools::{ctrl_pressed, shift_pressed};
use crate::file_dialog::{pick_file, pick_folder};
use crate::form::{ControlSpec, Lang, translate};
use crate::form_data_extra;
use crate::native::{CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages};
use crate::object_icon::{alpha_blend_over, resize_bicubic};
use crate::popups::{ProgressOptions, ProgressOverlay};
use crate::resources::Resources;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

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

/// `BN_CLICKED` / `STN_CLICKED` = 0.
const BN_CLICKED: u16 = 0;
/// `EN_CHANGE` (0x0300).
const EN_CHANGE: u16 = 0x0300;
/// `MB_ICONERROR` for native error notices.
const MB_ICONERROR: u32 = 0x10;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Owner + centring options (`$G_GUI_X + ($G_GUI_W - $GUIW) / 2` over the
/// 1600×692 shell); without a parent the window is centred on the monitor.
fn create_options(parent: HWND, width: i32, height: i32) -> CreateOptions {
    let over_parent = !parent.is_null();
    CreateOptions {
        position: None,
        owner: over_parent.then_some(parent),
        manual_guid: false,
        hidden: true,
        initial_text: &[],
        owner_offset: over_parent.then_some(((MAIN_W - width) / 2, (MAIN_H - height) / 2)),
    }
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

fn screen_cursor() -> Option<POINT> {
    let mut point: POINT = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetCursorPos(&mut point) };
    (ok != 0).then_some(point)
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
            let size = IMPORT_IMAGE_PIXELS;
            RgbaImage::from_pixel(size, size, Rgba([255, 0, 255, 255]))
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
        let display = image::imageops::resize(
            &self.preview,
            IMPORT_IMAGE_SIZE,
            IMPORT_IMAGE_SIZE,
            image::imageops::FilterType::Nearest,
        );
        self.form.set_image_rgba("$IPIC", &display);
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
    /// dialog finished (`result()` holds the outcome). Esc and Enter do nothing.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } if window == hwnd => {
                self.cancel_silent();
                true
            }
            UiEvent::Command { window, id, code } if window == hwnd => {
                let Some(var) = self.form.var_by_control_id(id) else {
                    return false;
                };
                let _ = code;
                match var {
                    "$IPIC" => {
                        let pixel = self.cursor_image_pixel().or(self.cursor_pixel);
                        if let Some((x, y)) = pixel {
                            self.pick_color_at_image_pixel(x, y, shift_pressed());
                        }
                        false
                    }
                    "$BTCHOOSEPENSIZE" => {
                        if code == EN_CHANGE || code == BN_CLICKED {
                            self.sync_inputs_from_form(shift_pressed());
                        }
                        false
                    }
                    "$BTCHOOSETRANPARENT" => {
                        if code == EN_CHANGE || code == BN_CLICKED {
                            self.sync_inputs_from_form(shift_pressed());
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
                        self.sync_inputs_from_form(shift_pressed());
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
    /// [`modgraphics_dir`]).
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

/// `$APPGFX`: the pictures and models of the game, and those of own mods.
pub(crate) fn modgraphics_dir(resources: &Resources) -> PathBuf {
    crate::paths::home(resources).join("modgraphics")
}

/// `$CURRENTICON`: `icon` of an object as a full path.
pub(crate) fn current_icon(resources: &Resources, icon: &str) -> Option<String> {
    let icon = icon.trim();
    if icon.is_empty() {
        return None;
    }
    let file = crate::object_icon::resolve_icon_path(resources, icon)
        .unwrap_or_else(|| modgraphics_dir(resources).join(icon.replace('/', "\\")));
    Some(file.to_string_lossy().into_owned())
}

/// A click on the big picture of an object (43645): another picture, or with
/// Ctrl the current one in the icon editor.
pub(crate) fn choose_object_icon(
    owner: HWND,
    lang: Lang,
    resources: &Resources,
    current: Option<&str>,
) -> Option<String> {
    let options = IconChooserOptions {
        current_icon: current,
        ctrl_pressed: ctrl_pressed(),
        ..Default::default()
    };
    get_item_image(owner, lang, resources, &options).map(|icon| icon.replace('/', "\\"))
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
        .unwrap_or_else(|| modgraphics_dir(resources));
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
            pick_file(
                parent,
                &translate(lang, "Choose image"),
                "Images (*.png;*.bmp;*.jpg;*.tga;*.gif)\0*.png;*.bmp;*.jpg;*.tga;*.gif\0",
                &initial,
                "",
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

// ---------------------------------------------------------------------------
// GENICONLIB menu trigger (52234–52237)
// ---------------------------------------------------------------------------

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
}

/// Observer of the real F38 [`ProgressOverlay`] during a `GENICONLIB` run
/// (tests/embedding): called synchronously at [`GenIconStage::Opened`] and
/// every [`GenIconStage::Updated`] while the overlay is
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

/// `GENICONLIB` (43150) into `destination`.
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
    let texts = resources.load_texts(lang).unwrap_or_default();
    let texts = texts.dictionary();
    let local = resources.cache_dir().join("local");
    let gui = GuiTranslations::load(&local.join(lang.gui_file_name())).ok();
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
    // success and error.
    drop(overlay);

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
    let folder = crate::paths::home(resources).join("Icons");
    let _ = fs::create_dir_all(&folder);
    let title = translate(lang, "Select destination folder");
    let destination = pick_folder(parent, &title, &folder)?;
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
