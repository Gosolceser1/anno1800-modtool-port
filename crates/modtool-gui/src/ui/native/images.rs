//! Pictures on controls.

use super::*;

impl NativeForm {
    /// Shows a picture on a picture control or a button. It is freed when the
    /// control gets another one or the window closes.
    pub(super) fn show_image(&self, control: HWND, kind: Kind, image: &RgbaImage) -> bool {
        let Some(picture) = Picture::new(image) else {
            return false;
        };
        let shown = picture.show(control, kind);
        self.pictures.borrow_mut().insert(control as isize, shown);
        true
    }

    /// `GUICtrlSetImage` with a file of the `res` folder.
    pub fn set_image(&self, var: &str, resources: &Resources, file: &str) {
        let kind = self.active_control(var).map(|(spec, _)| spec.kind);
        if let Some(image) = kind.and_then(|kind| table_image(resources, file, kind)) {
            self.set_image_rgba(var, &image);
        }
    }

    /// Shows a BMP, PNG, JPEG or DDS file. A control without pictures or a
    /// file that cannot be read changes nothing and gives `false`.
    pub fn set_image_path(&self, var: &str, path: &Path) -> bool {
        crate::windows::icon_ui::decode_image(path)
            .is_ok_and(|image| self.set_image_rgba(var, &image))
    }

    pub fn set_image_rgba(&self, var: &str, image: &RgbaImage) -> bool {
        match self.active_control(var) {
            Some((spec, control)) if matches!(spec.kind, Kind::Pic | Kind::Button) => {
                self.show_image(control, spec.kind, image)
            }
            _ => false,
        }
    }

    /// The next frame of a moving picture: shows it as `set_image_rgba` does,
    /// but writes it into the bitmap that the control shows where that can
    /// be done. A new bitmap for each frame is most of what a frame costs.
    pub fn update_image_rgba(&self, var: &str, mut image: RgbaImage) -> bool {
        let Some((_, control)) = self.active_control(var) else {
            return false;
        };
        let shown = self.image_bitmap_handle(var).unwrap_or_default() as HBITMAP;
        // Only a bitmap that this form put there, and frees, is its own.
        let own = self
            .pictures
            .borrow()
            .get(&(control as isize))
            .map(Picture::handle);
        if !shown.is_null() && own == Some(shown) && pictures::rewrite(shown, &mut image) {
            // The control paints itself anew when its turn comes.
            unsafe { InvalidateRect(control, std::ptr::null(), 0) };
            return true;
        }
        self.set_image_rgba(var, &image)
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

    /// One pixel (red, green, blue, alpha) of what a control shows, for tests.
    pub fn image_pixel(&self, var: &str, x: u32, y: u32) -> Option<[u8; 4]> {
        inspect::bitmap_pixel(self.image_bitmap_handle(var)?, x, y)
    }
}
