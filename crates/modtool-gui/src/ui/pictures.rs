//! Image files and pixels as Windows bitmaps on picture controls, buttons,
//! menus and lists.

use std::path::Path;
use std::ptr::null_mut;

use image::RgbaImage;
use image::imageops::{self, FilterType};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    GetDIBits, GetObjectW, HBITMAP, HDC, ReleaseDC, SetDIBitsToDevice,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETIMAGE, BM_SETIMAGE, CopyImage, GetWindowRect, IMAGE_BITMAP, LR_CREATEDIBSECTION,
    STM_GETIMAGE, STM_SETIMAGE, SendMessageW,
};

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
        for (target, pixel) in target.chunks_exact_mut(4).zip(image.pixels()) {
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
        Self::new(&resized(&image, width, height))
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
    for pixel in bits.chunks_exact_mut(4) {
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
