//! Image files and pixels as Windows bitmaps on picture controls, buttons,
//! menus and lists.

use std::path::Path;
use std::ptr::null_mut;

use image::RgbaImage;
use image::imageops::{self, FilterType};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    GetDIBits, GetObjectW, HBITMAP, HDC, ReleaseDC, SetDIBits, SetDIBitsToDevice,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETIMAGE, BM_SETIMAGE, CopyImage, GetWindowRect, IMAGE_BITMAP, LR_CREATEDIBSECTION,
    STM_GETIMAGE, STM_SETIMAGE, SendMessageW,
};

use crate::editors::object_icon::{premultiplied, resize_bicubic};
use crate::ui::form::Kind;

/// Largest width and height of a picture.
const MAX_EDGE: u32 = 8192;

/// A bitmap that is freed with its owner.
#[derive(Debug)]
pub struct Picture(HBITMAP);

impl Picture {
    /// `None` for an empty image and for more than 8192 pixels in a row.
    pub fn new(image: &RgbaImage) -> Option<Self> {
        let (width, height) = image.dimensions();
        if !(1..=MAX_EDGE).contains(&width) || !(1..=MAX_EDGE).contains(&height) {
            return None;
        }
        let info = bitmap_info(width as i32, height as i32);
        let mut bits = null_mut();
        let bitmap = unsafe {
            CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0)
        };
        if bitmap.is_null() {
            return None;
        }
        let target = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), image.len()) };
        for (target, pixel) in target.as_chunks_mut::<4>().0.iter_mut().zip(image.pixels()) {
            let [r, g, b, a] = pixel.0;
            target.copy_from_slice(&[b, g, r, a]);
        }
        Some(Self(bitmap))
    }

    /// An image file in another size (`SCALEFILETOHBITMAP` 43330).
    pub fn from_file(path: &Path, width: u32, height: u32) -> Option<Self> {
        if width > MAX_EDGE || height > MAX_EDGE {
            return None;
        }
        let image = crate::windows::icon_ui::decode_image(path).ok()?;
        let image = resize_bicubic(&image, width, height);
        Self::new(&premultiplied(image))
    }

    pub fn handle(&self) -> HBITMAP {
        self.0
    }

    /// Puts the picture on a picture control or a button and returns what the
    /// control shows from now on: Windows makes its own copy of a picture with
    /// an alpha channel and leaves it to the program to free it.
    #[must_use = "the control loses its picture when this is dropped"]
    pub fn show(self, control: HWND, kind: Kind) -> Self {
        let (set, get, picture) = match kind {
            Kind::Pic => (STM_SETIMAGE, STM_GETIMAGE, self.stretched(control)),
            _ => (BM_SETIMAGE, BM_GETIMAGE, self),
        };
        let shown = unsafe {
            SendMessageW(control, set, IMAGE_BITMAP as usize, picture.0 as isize);
            SendMessageW(control, get, IMAGE_BITMAP as usize, 0) as HBITMAP
        };
        if shown.is_null() || shown == picture.0 {
            picture
        } else {
            Self(shown)
        }
    }

    /// AutoIt stretches the image of a picture control to the control's size.
    fn stretched(self, control: HWND) -> Self {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(control, &mut rect) };
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width <= 0 || height <= 0 || size(self.0) == Some((width, height)) {
            return self;
        }
        let copy = unsafe { CopyImage(self.0, IMAGE_BITMAP, width, height, LR_CREATEDIBSECTION) };
        if copy.is_null() { self } else { Self(copy) }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

/// `image` in another size.
pub fn resized(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if image.dimensions() == (width, height) {
        return image.clone();
    }
    imageops::resize(image, width, height, FilterType::Triangle)
}

/// The transparency of a 32-bit bitmap file (`res\\lv_*.bmp`). Lists show it,
/// GDI+ and the picture library leave it out.
pub fn apply_bitmap_alpha(path: &Path, image: &mut RgbaImage) {
    let Ok(file) = std::fs::read(path) else {
        return;
    };
    let number = |at: usize| Some(i32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let (Some(start), Some(rows)) = (number(10), number(22)) else {
        return;
    };
    let (width, height) = image.dimensions();
    let pixels = file.get(start as usize..).unwrap_or_default();
    let known = file.starts_with(b"BM") && file.get(28..30) == Some(&[32, 0]);
    let alpha: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .collect();
    let size = (width * height) as usize;
    if !known || alpha.len() < size || alpha[..size].iter().all(|&alpha| alpha == 0) {
        return;
    }
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let row = if rows > 0 { height - 1 - y } else { y };
        pixel.0[3] = alpha[(row * width + x) as usize];
    }
}

/// Width and height of a bitmap.
pub fn size(bitmap: HBITMAP) -> Option<(i32, i32)> {
    let mut info: BITMAP = unsafe { std::mem::zeroed() };
    let length = size_of::<BITMAP>() as i32;
    let known = unsafe { GetObjectW(bitmap, length, (&raw mut info).cast()) } != 0;
    known.then(|| (info.bmWidth, info.bmHeight.abs()))
}

/// The pixels of a bitmap.
pub fn pixels(bitmap: HBITMAP) -> Option<RgbaImage> {
    let (width, height) = size(bitmap)?;
    let mut image = RgbaImage::new(width as u32, height as u32);
    let mut info = bitmap_info(width, height);
    let lines = unsafe {
        let screen = GetDC(null_mut());
        let bits = image.as_mut_ptr().cast();
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            height as u32,
            bits,
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(null_mut(), screen);
        lines
    };
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    (lines == height).then_some(image)
}

/// Writes another picture into a bitmap that is already on show, which spares
/// a moving picture a new bitmap for each of its frames. That works for an
/// opaque picture of the bitmap's size and a bitmap of 32 bits, as
/// `Picture::new` makes them and as a picture control copies them. `false`:
/// they are not such a pair, and the bitmap is as it was.
///
/// The picture is given up for it: its colours are put in the order of
/// Windows where they lie, and are back in their own if it did not work.
pub fn rewrite(bitmap: HBITMAP, image: &mut RgbaImage) -> bool {
    let mut own: BITMAP = unsafe { std::mem::zeroed() };
    let length = size_of::<BITMAP>() as i32;
    let known = unsafe { GetObjectW(bitmap, length, (&raw mut own).cast()) } != 0;
    let (width, height) = image.dimensions();
    let fits = (own.bmWidth, own.bmHeight.abs()) == (width as i32, height as i32);
    if !known || !fits || own.bmBitsPixel != 32 {
        return false;
    }
    let swap = |image: &mut RgbaImage| {
        let mut opaque = 255;
        for pixel in image.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            opaque &= pixel[3];
        }
        opaque == 255
    };
    // Windows keeps the colours of a picture that is not opaque multiplied by
    // its alpha; that is left to it.
    let opaque = swap(image);
    let info = bitmap_info(width as i32, height as i32);
    // SAFETY: the size was compared above, so the picture has the four bytes
    // for each pixel of the bitmap that Windows reads from it.
    let written = opaque
        && unsafe {
            let screen = GetDC(null_mut());
            let bits = image.as_ptr().cast();
            let lines = SetDIBits(screen, bitmap, 0, height, bits, &info, DIB_RGB_COLORS);
            ReleaseDC(null_mut(), screen);
            lines == height as i32
        };
    if !written {
        swap(image);
    }
    written
}

/// Draws straight onto a window, also from another thread. The window forgets
/// it when it paints itself.
pub fn draw(window: HWND, at: (i32, i32), image: &RgbaImage) {
    unsafe {
        let screen = GetDC(window);
        draw_on(screen, at, image);
        ReleaseDC(window, screen);
    }
}

/// Draws while a window paints itself.
pub fn draw_on(target: HDC, (x, y): (i32, i32), image: &RgbaImage) {
    let (width, height) = image.dimensions();
    let mut bits = image.as_raw().clone();
    for pixel in bits.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let info = bitmap_info(width as i32, height as i32);
    unsafe {
        SetDIBitsToDevice(
            target,
            x,
            y,
            width,
            height,
            0,
            0,
            0,
            height,
            bits.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

/// 32 bits per pixel, first row on top.
fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitmap_file_keeps_its_transparency() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("icon.bmp");
        let mut file = vec![0; 54];
        file[..2].copy_from_slice(b"BM");
        for (at, value) in [(10, 54), (14, 40), (18, 1), (22, 2), (26, 32 << 16 | 1)] {
            file[at..at + 4].copy_from_slice(&i32::to_le_bytes(value));
        }
        file.extend([1, 2, 3, 40, 4, 5, 6, 0]); // from the lowest row up
        std::fs::write(&path, file).unwrap();
        let mut image = crate::windows::icon_ui::decode_image(&path).unwrap();
        apply_bitmap_alpha(&path, &mut image);
        assert_eq!(image.get_pixel(0, 0).0, [6, 5, 4, 0]);
        assert_eq!(image.get_pixel(0, 1).0, [3, 2, 1, 40]);
    }

    /// Two rows of three pixels, each pixel another colour.
    fn coloured(first: u8, alpha: u8) -> RgbaImage {
        RgbaImage::from_fn(3, 2, |x, y| {
            let own = first + (y * 3 + x) as u8 * 10;
            image::Rgba([own, own + 1, own + 2, alpha])
        })
    }

    #[test]
    fn another_picture_is_written_into_a_bitmap_that_is_on_show() {
        let (one, other) = (coloured(1, 255), coloured(100, 255));
        let picture = Picture::new(&one).unwrap();
        assert_eq!(pixels(picture.handle()), Some(one.clone()));
        assert!(rewrite(picture.handle(), &mut other.clone()));
        assert_eq!(pixels(picture.handle()), Some(other.clone()));

        // A copy that Windows makes may have its lowest row first.
        let copy = unsafe {
            CopyImage(picture.handle(), IMAGE_BITMAP, 3, 2, LR_CREATEDIBSECTION) as HBITMAP
        };
        assert!(!copy.is_null());
        let copy = Picture(copy);
        assert!(rewrite(copy.handle(), &mut one.clone()));
        assert_eq!(pixels(copy.handle()), Some(one));
        assert_eq!(pixels(picture.handle()), Some(other), "each its own");
    }

    #[test]
    fn only_an_opaque_picture_of_the_same_size_is_written_into_a_bitmap() {
        let one = coloured(1, 255);
        let picture = Picture::new(&one).unwrap();
        let mut wider = RgbaImage::from_pixel(4, 2, image::Rgba([9, 8, 7, 255]));
        assert!(!rewrite(picture.handle(), &mut wider));
        let mut higher = RgbaImage::from_pixel(3, 3, image::Rgba([9, 8, 7, 255]));
        assert!(!rewrite(picture.handle(), &mut higher));
        let mut clear = coloured(100, 128);
        assert!(!rewrite(picture.handle(), &mut clear));
        assert_eq!(pixels(picture.handle()), Some(one), "it was left alone");
        assert_eq!(clear, coloured(100, 128), "and so was the picture");
        assert_eq!(wider.get_pixel(0, 0).0, [9, 8, 7, 255]);
        assert!(!rewrite(null_mut(), &mut coloured(1, 255)), "no bitmap");
    }
}
