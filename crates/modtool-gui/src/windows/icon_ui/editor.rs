//! The "Simple Icon Editor" (`IMPORTIMAGE` 43415).
//!
//! Differences from the original:
//! * The transparent colour is compared per channel; the original swapped the
//!   colour bytes (43582).
//! * Painting follows the preview wherever the window is; the original assumed
//!   the top left corner of the screen.
//!
//! Enter and Escape do nothing, Cancel writes the unchanged picture.

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC, ScreenToClient};
use windows_sys::Win32::UI::Controls::UDM_SETRANGE32;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetAsyncKeyState, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, PostMessageW, SendMessageW, SetForegroundWindow, WM_CLOSE,
};

use super::{ICON_SIZE, MB_ICONERROR, decode_image, write_png};
use crate::editors::editor_tools::shift_pressed;
use crate::editors::object_icon::{DEFAULT_BACKDROP, alpha_blend_over, resize_bicubic};
use crate::program::resources::Resources;
use crate::tables;
use crate::ui::form::Lang;
use crate::ui::native::{
    CreateOptions, NativeForm, UiEvent, drain_events, message_box, pump_messages,
};

/// The size of the main window, for the position over it.
const MAIN_W: i32 = 1600;
const MAIN_H: i32 = 692;
/// Every pixel of the icon is shown as 4 x 4 pixels.
const ZOOM: i32 = 4;
const BN_CLICKED: u16 = 0;
const EN_CHANGE: u16 = 0x0300;

pub struct IconEditor {
    pub form: NativeForm,
    destination: PathBuf,
    /// The picture before the changes (`$ORG`).
    original: RgbaImage,
    /// The changed picture (`$IMG`).
    pub image: RgbaImage,
    /// What is behind transparent pixels (`$IMGB`).
    pub background: RgbaImage,
    /// The picture as shown.
    pub preview: RgbaImage,
    /// The chosen colour, and the range that becomes transparent.
    pub color: [u8; 3],
    pub min_color: [u8; 3],
    pub max_color: [u8; 3],
    pub tolerance: i32,
    pub pen_size: i32,
    pub solid_background: bool,
    pub restore_mode: bool,
    /// A colour was chosen.
    key_active: bool,
    last_sample: Option<u32>,
    cursor_pixel: Option<(u32, u32)>,
    painting: bool,
    pub error: Option<String>,
    /// Save or Cancel wrote the file.
    pub written: bool,
}

impl IconEditor {
    pub fn open(
        parent: HWND,
        lang: Lang,
        resources: &Resources,
        source: &Path,
        destination: &Path,
    ) -> Result<Self, String> {
        let icon = |file: &Path| {
            let picture = decode_image(file)?;
            Ok::<_, String>(resize_bicubic(&picture, ICON_SIZE, ICON_SIZE))
        };
        let original = icon(source)?;
        let background = resources
            .res_file("back_empty.bmp")
            .ok_or("res/back_empty.bmp not found")?;
        let background = icon(&background)?;

        let table = tables::form("F06").ok_or("no table of the icon editor")?;
        let owner = (!parent.is_null()).then_some(parent);
        let offset = (
            (MAIN_W - table.window.width) / 2,
            (MAIN_H - table.window.height) / 2,
        );
        let options = CreateOptions {
            owner,
            hidden: true,
            owner_offset: owner.map(|_| offset),
            ..CreateOptions::default()
        };
        let form =
            NativeForm::create(&table.window, table.controls, &[], resources, lang, options)?;
        form.set_checked("$RICLEAR", true);
        // GUICTRLPNG (58246)
        for (button, file) in [("$TB1", "mb_left.png"), ("$TB2", "mb_right.png")] {
            let files = (
                resources.res_file(DEFAULT_BACKDROP),
                resources.res_file(file),
            );
            if let ((Some(back), Some(mouse)), Some((w, h))) = (files, form.control_size(button)) {
                let mut picture = resize_bicubic(&decode_image(&back)?, w, h);
                alpha_blend_over(&mut picture, &resize_bicubic(&decode_image(&mouse)?, w, h));
                form.set_image_rgba(button, &picture);
            }
        }
        for (instance, low, high) in [("F06-I0017", 1, 512), ("F06-I0020", 0, 255)] {
            if let Some(updown) = form.hwnd_by_instance(instance) {
                unsafe {
                    SendMessageW(updown, UDM_SETRANGE32, low, high);
                }
            }
        }
        let mut editor = Self {
            form,
            destination: destination.to_path_buf(),
            image: original.clone(),
            original,
            background,
            preview: RgbaImage::new(ICON_SIZE, ICON_SIZE),
            color: [0; 3],
            min_color: [0; 3],
            max_color: [0; 3],
            tolerance: 8,
            pen_size: 4,
            solid_background: false,
            restore_mode: false,
            key_active: false,
            last_sample: None,
            cursor_pixel: None,
            painting: false,
            error: None,
            written: false,
        };
        editor.refresh_preview();
        editor.form.show();
        Ok(editor)
    }

    /// Wait until the window closes. Tells if the file was written.
    pub(super) fn run(mut self, parent: HWND) -> bool {
        unsafe {
            EnableWindow(parent, 0);
        }
        let mut parent_close = false;
        let mut finished = false;
        while !finished && self.form.is_alive() && pump_messages(15) {
            self.poll_pointer();
            for event in drain_events() {
                parent_close =
                    matches!(event, UiEvent::Close { window } if window == parent as isize);
                finished = parent_close || self.handle_event(event);
                if finished {
                    break;
                }
            }
            if let Some(error) = self.error.take() {
                message_box(parent, &error, "ModTool", MB_ICONERROR);
            }
        }
        let written = self.written;
        drop(self);
        unsafe {
            EnableWindow(parent, 1);
            SetForegroundWindow(parent);
            if parent_close {
                PostMessageW(parent, WM_CLOSE, 0, 0);
            }
        }
        written
    }

    /// Another colour or tolerance: the range that becomes transparent.
    fn update_range(&mut self) {
        let moved = |by: i32| {
            self.color
                .map(|part| (i32::from(part) + by).clamp(0, 255) as u8)
        };
        (self.min_color, self.max_color) = (moved(-self.tolerance), moved(self.tolerance));
        self.key_active = true;
        self.refresh_preview();
    }

    /// The chosen range becomes transparent in the picture (43577).
    fn bake_range(&mut self) {
        clear_range(&mut self.image, self.min_color, self.max_color);
    }

    fn refresh_preview(&mut self) {
        self.preview = if self.solid_background {
            RgbaImage::from_pixel(ICON_SIZE, ICON_SIZE, Rgba([255, 0, 255, 255]))
        } else {
            self.background.clone()
        };
        let mut layer = self.image.clone();
        if self.key_active {
            clear_range(&mut layer, self.min_color, self.max_color);
        }
        alpha_blend_over(&mut self.preview, &layer);
        let size = ICON_SIZE * ZOOM as u32;
        let nearest = image::imageops::FilterType::Nearest;
        let shown = image::imageops::resize(&self.preview, size, size, nearest);
        self.form.set_image_rgba("$IPIC", &shown);
    }

    fn show_sample(&mut self, [r, g, b]: [u8; 3]) {
        let value = u32::from_be_bytes([0, r, g, b]);
        if self.last_sample.replace(value) != Some(value) {
            self.form.set_bk_color_var("$SAMPLE", Some(value));
        }
    }

    /// Choose the colour of a pixel; with Shift the last one and the new one
    /// stay transparent (43576).
    pub fn pick_color(&mut self, x: u32, y: u32, shift: bool) {
        if shift {
            self.bake_range();
        }
        let [r, g, b, _] = self.preview.get_pixel(x, y).0;
        self.color = [r, g, b];
        self.show_sample(self.color);
        self.update_range();
        if shift {
            self.bake_range();
        }
    }

    fn set_restore_mode(&mut self, restore: bool) {
        self.restore_mode = restore;
        self.form.set_checked("$RIRESTORE", restore);
        self.form.set_checked("$RICLEAR", !restore);
    }

    /// The two number fields (43519).
    fn read_numbers(&mut self) {
        let read = |var: &str| self.form.text(var).trim().parse().unwrap_or(0);
        let typed: i32 = read("$BTCHOOSETRANPARENT");
        let tolerance = typed.clamp(0, 255);
        if tolerance != typed {
            self.form
                .set_text("$BTCHOOSETRANPARENT", &tolerance.to_string());
        }
        // Any larger pen covers the whole icon, too.
        let pen_size = read("$BTCHOOSEPENSIZE").clamp(0, 512);
        let shift = shift_pressed();
        if shift {
            self.bake_range();
        }
        self.pen_size = pen_size;
        self.tolerance = tolerance;
        self.update_range();
        if shift {
            self.bake_range();
        }
    }

    /// The pen is a cross of two rectangles (43533): it writes the chosen
    /// colour, or the pixels from before the changes.
    pub fn paint(&mut self, x: i32, y: i32) {
        let pen = self.pen_size;
        let thin = (pen / 2).max(1);
        let [r, g, b] = self.color;
        for (left, top, width, height) in [
            (x - pen / 4, y - pen / 2, thin, pen),
            (x - pen / 2, y - pen / 4, pen, thin),
        ] {
            let size = ICON_SIZE as i32;
            for y in top.max(0)..(top + height).min(size) {
                for x in left.max(0)..(left + width).min(size) {
                    let (x, y) = (x as u32, y as u32);
                    let pixel = if self.restore_mode {
                        *self.original.get_pixel(x, y)
                    } else {
                        Rgba([r, g, b, 255])
                    };
                    self.image.put_pixel(x, y, pixel);
                }
            }
        }
        self.key_active = true;
        self.refresh_preview();
    }

    /// The pixel of the icon under the mouse.
    fn pixel_under_cursor(&self) -> Option<(u32, u32)> {
        let picture = self.form.hwnd_by_var("$IPIC")?;
        let mut point = POINT { x: 0, y: 0 };
        let known =
            unsafe { GetCursorPos(&mut point) != 0 && ScreenToClient(picture, &mut point) != 0 };
        let inside = 0..ICON_SIZE as i32 * ZOOM;
        (known && inside.contains(&point.x) && inside.contains(&point.y))
            .then_some(((point.x / ZOOM) as u32, (point.y / ZOOM) as u32))
    }

    /// The colour under the mouse, and painting with the right button (43504).
    fn poll_pointer(&mut self) {
        self.cursor_pixel = self.pixel_under_cursor();
        let pressed = unsafe { GetAsyncKeyState(VK_RBUTTON as i32) < 0 };
        if self.painting && !pressed {
            self.end_stroke();
        }
        let Some((x, y)) = self.cursor_pixel else {
            // The sample shows what is under the mouse everywhere (43500).
            if let Some(color) = screen_pixel() {
                self.show_sample(color);
            }
            return;
        };
        let [r, g, b, _] = self.preview.get_pixel(x, y).0;
        self.show_sample([r, g, b]);
        if pressed {
            if !self.painting {
                self.bake_range();
                self.painting = true;
            }
            self.paint(x as i32, y as i32);
        }
    }

    /// The right button is up again: what was deleted stays transparent when
    /// another colour is chosen (43570).
    pub fn end_stroke(&mut self) {
        self.painting = false;
        self.bake_range();
        self.refresh_preview();
    }

    /// Save (43621) writes the changed picture, Cancel (43616) the old one.
    fn write(&mut self, save: bool) -> bool {
        if save {
            self.bake_range();
        }
        let picture = if save { &self.image } else { &self.original };
        self.error = write_png(picture, &self.destination).err();
        self.written = self.error.is_none();
        self.written
    }

    /// Tells if the window has to close.
    pub fn handle_event(&mut self, event: UiEvent) -> bool {
        let hwnd = self.form.hwnd as isize;
        match event {
            UiEvent::Close { window } => return window == hwnd,
            UiEvent::Command { window, id, code } if window == hwnd => {
                match self.form.var_by_control_id(id).unwrap_or_default() {
                    "$IPIC" => {
                        if let Some((x, y)) = self.pixel_under_cursor().or(self.cursor_pixel) {
                            self.pick_color(x, y, shift_pressed());
                        }
                    }
                    "$BTCHOOSEPENSIZE" | "$BTCHOOSETRANPARENT"
                        if code == EN_CHANGE || code == BN_CLICKED =>
                    {
                        self.read_numbers();
                    }
                    "$CBIUSEMAGENTA" => {
                        self.solid_background = self.form.is_checked("$CBIUSEMAGENTA");
                        self.update_range();
                    }
                    "$RIRESTORE" => self.set_restore_mode(true),
                    "$RICLEAR" => self.set_restore_mode(false),
                    "$BTICLOSE" => return self.write(false),
                    "$BTISAVE" => return self.write(true),
                    _ => {}
                }
            }
            UiEvent::Notify { window, id, .. } if window == hwnd => {
                if let Some("F06-I0017" | "F06-I0020") = self.form.instance_by_control_id(id) {
                    self.read_numbers();
                }
            }
            _ => {}
        }
        false
    }
}

/// `UPDATETRANSPARENCY` (43634)
fn clear_range(image: &mut RgbaImage, min: [u8; 3], max: [u8; 3]) {
    for pixel in image.pixels_mut() {
        if (0..3).all(|part| (min[part]..=max[part]).contains(&pixel.0[part])) {
            *pixel = Rgba([0; 4]);
        }
    }
}

/// The colour under the mouse on the screen.
fn screen_pixel() -> Option<[u8; 3]> {
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        let screen = GetDC(std::ptr::null_mut());
        let color = GetPixel(screen, point.x, point.y);
        ReleaseDC(std::ptr::null_mut(), screen);
        let [r, g, b, _] = color.to_le_bytes();
        (color != CLR_INVALID).then_some([r, g, b])
    }
}
